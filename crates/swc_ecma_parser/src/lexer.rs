use std::hint::cold_path;

use memchr::{memchr, memchr2, memchr3};
use swc_next_allocator::Allocator;
use swc_next_allocator::vec::ArenaVec;
use swc_next_ecma_ast::{
    Comment, CommentKind, CommentPosition, Span, is_ident_continue_ascii, is_ident_start_ascii,
};

use swc_next_simd::memchr::memchr4;
use swc_next_simd::prelude::*;

use super::CommentMode;
use super::config::{NoTokenParserConfig, ParserConfig};
use super::token::{Token, TokenFlag, TokenTag, flag_mask};
use super::unicode_id::{can_continue_id, can_start_id};
use super::util::{
    code_point_at, is_multi_byte_space, parse_hex2, parse_octal, parse_unicode_escape,
    unicode_separator_len,
};

mod scan_ident;

use scan_ident::{IdentifierScanner, is_identifier_byte};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LexicalError {
    UnterminatedString,
    NonTerminatedTemplateLiteral,
    UnterminatedRegexLiteral,
    InvalidRegexLineTerminator,
    InvalidIdentifierStart,
    InvalidIdentifierContinue,
    UnterminatedMultiLineComment,
    InvalidUnicodeEscape,
    InvalidHexEscape,
    InvalidOctalEscape,
    InvalidOctalLiteralDigit,
    InvalidBinaryLiteral,
    InvalidHexLiteral,
    InvalidExponentPart,
    NumericSeparatorMisuse,
    ConsecutiveNumericSeparators,
    InvalidBigIntSuffix,
    IdentifierAfterNumericLiteral,
    InvalidUtf8,
    JsxIdentifierCannotContainEscapes,
    JsxIdentifierCannotStartWithBackslash,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandleTokenMode {
    Append,
    Replace,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LexerState {
    pub token_flags: u8,
    /// Tag of the token before the one being read, used only by the trivia
    /// scanner. Fast paths do not update it; [`Lexer::next_token`] takes it
    /// from its target instead. An `Eof` target is a placeholder unless
    /// [`Lexer::handle_token`] already recorded `Eof` here.
    previous_token_tag: Option<TokenTag>,
    /// End offset of the most recently consumed token.
    pub(super) prev_token_end: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hashbang {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegexResult {
    pub span: Span,
    pub pattern: Span,
    pub flags: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EscapeContext {
    String,
    Template,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ConsumeUnicodeContext {
    IdentifierStart,
    IdentifierContinue,
    Normal,
}

#[derive(Clone, Debug)]
pub struct Lexer<'a, C: ParserConfig = NoTokenParserConfig> {
    source: &'a [u8],
    identifiers: IdentifierScanner,

    /// Whether Annex B HTML-like comments are recognized.
    allow_html_like_comments: bool,
    comment_mode: CommentMode,
    pub(crate) decode_jsx_html_entities: bool,
    pub(crate) hashbang: Option<Hashbang>,

    pub(crate) config: C,
    pub(crate) tokens: ArenaVec<'a, Token>,
    pub(crate) comments: ArenaVec<'a, Comment>,
    /// Annex B comments which become errors if an unambiguous program resolves
    /// to a module.
    pub(crate) module_mode_errors: ArenaVec<'a, Span>,
    /// The first comment that may still need an attachment. Later comments
    /// in this suffix may already be trailing.
    pub(crate) processed_comments: usize,

    pub(crate) cursor: u32,
    pub(crate) state: LexerState,
}

impl<'a, C: ParserConfig> Lexer<'a, C> {
    pub fn init(
        allocator: &'a Allocator,
        source: &'a str,
        allow_html_like_comments: bool,
        comment_mode: CommentMode,
        config: C,
    ) -> Self {
        debug_assert!(u32::try_from(source.len()).is_ok());
        // Large generated files commonly contain enough comments for repeated
        // growth to show up in parser profiles. Keep the estimate proportional
        // to the source while bounding the reservation to a small fraction of
        // its size. Below 2 MiB, the bounded growth cost is lower than the
        // up-front allocation on comment-light sources.
        let comment_capacity =
            if comment_mode == CommentMode::Flat && source.len() >= 2 * 1024 * 1024 {
                source.len() / 256
            } else {
                0
            };

        let tokens = if config.tokens() {
            ArenaVec::with_capacity_in((source.len() / 3).max(64), allocator)
        } else {
            ArenaVec::new_in(allocator)
        };

        let mut lexer = Self {
            config,
            comments: ArenaVec::with_capacity_in(comment_capacity, allocator),
            module_mode_errors: ArenaVec::new_in(allocator),
            processed_comments: 0,
            tokens,
            comment_mode,
            decode_jsx_html_entities: false,
            source: source.as_bytes(),
            identifiers: IdentifierScanner::new(source.as_bytes()),
            cursor: 0,
            allow_html_like_comments,
            hashbang: None,
            state: LexerState::default(),
        };
        lexer.skip_hashbang();
        if lexer.hashbang.is_some() {
            lexer.state.prev_token_end = lexer.cursor;
        }
        lexer
    }

    fn skip_hashbang(&mut self) {
        debug_assert_eq!(self.cursor, 0);
        if self.source.len() >= 2 && self.source[0] == b'#' && self.source[1] == b'!' {
            let mut end = 2u32;
            // HashbangComment uses SingleLineCommentChars, so all four
            // ECMAScript line terminators end it: LF, CR, LS, and PS.
            while (end as usize) < self.source.len() {
                let byte = self.source[end as usize];
                if byte == b'\n'
                    || byte == b'\r'
                    || (byte == 0xE2 && unicode_separator_len(self.source, end as usize) > 0)
                {
                    break;
                }
                end += 1;
            }
            self.hashbang = Some(Hashbang {
                start: 2,
                len: end - 2,
            });
            self.cursor = end;
        }
    }

    /// Reads the next token into `target`. `target` must hold the last token
    /// read, or an `Eof` placeholder before the first token.
    #[inline]
    pub fn next_token(&mut self, target: &mut Token) -> Result<(), LexicalError> {
        self.read_next_token(target)?;
        self.handle_token(*target, HandleTokenMode::Append);
        Ok(())
    }

    /// Reads a token inside a JSX tag using JSX name and attribute rules.
    #[inline]
    pub(crate) fn next_jsx_tag_token(&mut self, target: &mut Token) -> Result<(), LexicalError> {
        if self.try_next_jsx_tag_token(target) {
            return Ok(());
        }
        self.read_next_jsx_tag_token(target)?;
        self.handle_token(*target, HandleTokenMode::Append);
        Ok(())
    }

    /// Reads the value after a JSX attribute's `=`.
    #[inline]
    pub(crate) fn next_jsx_attribute_value(
        &mut self,
        target: &mut Token,
    ) -> Result<(), LexicalError> {
        if let Some((start, byte, line_break)) = self.jsx_token_start() {
            let end = match byte {
                b'{' => Some((TokenTag::LeftBrace, start + 1)),
                b'<' if !matches!(self.source.get(start + 1), Some(b'=' | b'<' | b'!')) => {
                    Some((TokenTag::LessThan, start + 1))
                }
                b'"' | b'\'' if !self.decode_jsx_html_entities => {
                    memchr(byte, &self.source[start + 1..])
                        .map(|offset| (TokenTag::StringLiteral, start + offset + 2))
                }
                b'"' | b'\'' => {
                    let content = &self.source[start + 1..];
                    memchr2(byte, b'&', content).and_then(|offset| {
                        (content[offset] == byte)
                            .then_some((TokenTag::StringLiteral, start + offset + 2))
                    })
                }
                _ => None,
            };
            if let Some((tag, end)) = end {
                self.finish_fast_jsx_token(target, tag, start, end, line_break);
                return Ok(());
            }
        }
        self.read_next_jsx_tag_token(target)?;
        self.handle_token(*target, HandleTokenMode::Append);
        Ok(())
    }

    /// Reads common tokens without entering the full trivia and token scanner.
    /// On failure, the cursor is unchanged so trivia keeps its original context.
    ///
    /// Token flags are kept in a local instead of [`LexerState::token_flags`],
    /// which stays clear between tokens.
    #[inline]
    pub(crate) fn try_next_token(&mut self, target: &mut Token) -> bool {
        debug_assert_eq!(self.state.token_flags, 0);
        let mut start = self.cursor;
        let Some(mut byte) = self.source.get(start as usize).copied() else {
            return false;
        };
        if byte == b' ' {
            start += 1;
            let Some(next) = self.source.get(start as usize).copied() else {
                return false;
            };
            byte = next;
        } else if byte == b'\n' {
            let Some((next_start, next)) = self.skip_line_feed_indentation(start) else {
                return false;
            };
            // Every scanner below leaves the cursor unchanged on failure, so a line
            // feed is rescanned by the trivia scanner with its original context.
            return self.try_next_token_at::<true>(target, next_start, next);
        }

        self.try_next_token_at::<false>(target, start, byte)
    }

    /// Reads a fast-path token at `start`. `LINE_BREAK` is a constant so each
    /// copy builds its token flags without keeping them in a register.
    #[inline]
    fn try_next_token_at<const LINE_BREAK: bool>(
        &mut self,
        target: &mut Token,
        start: u32,
        byte: u8,
    ) -> bool {
        let flags = fast_token_flags(LINE_BREAK);
        let class = FAST_CLASS[byte as usize];

        if class == FastClass::Punctuation {
            self.cursor = start + 1;
            *target = Token::new(start, start + 1, SIMPLE_PUNCT_TAG[byte as usize], flags);
            self.handle_fast_token(*target);
            return true;
        } else if class == FastClass::Identifier {
            return self.try_identifier_token::<LINE_BREAK>(target, start);
        }

        /// Scans a token of one of the classes the two tests above do not cover, and returns
        /// `false` when the token needs the full scanner. `#[cold]` names it the rare path, which
        /// is what keeps the jump table out of the hot code above.
        #[cold]
        fn cold_class_token<C: ParserConfig, const LINE_BREAK: bool>(
            lexer: &mut Lexer<'_, C>,
            target: &mut Token,
            start: u32,
            byte: u8,
            class: FastClass,
            flags: u8,
        ) -> bool {
            match class {
                FastClass::Digit => {
                    if !lexer.scan_decimal_integer(start, byte, flags, target) {
                        return false;
                    }
                }
                FastClass::Dot => {
                    if lexer
                        .source
                        .get(start as usize + 1)
                        .is_some_and(|byte| *byte == b'.' || byte.is_ascii_digit())
                    {
                        return false;
                    }
                    lexer.cursor = start + 1;
                    *target = Token::new(start, start + 1, TokenTag::Dot, flags);
                }
                FastClass::Operator => {
                    let end = start + 1;
                    // A second byte outside this set ends the operator, so the token is
                    // one byte long and does not need the full punctuation scan.
                    let Some(&next) = lexer.source.get(end as usize) else {
                        return lexer.try_operator_token::<LINE_BREAK>(target, start, byte, 0);
                    };
                    if OPERATOR_EXTENDS[next as usize] {
                        return lexer.try_operator_token::<LINE_BREAK>(target, start, byte, next);
                    }
                    lexer.cursor = end;
                    *target = Token::new(start, end, OPERATOR_TAG[byte as usize], flags);
                }
                FastClass::Quote => {
                    return lexer.try_string_token::<LINE_BREAK>(target, start, byte);
                }
                FastClass::Slash => {
                    let next = lexer.source.get(start as usize + 1).copied();
                    if matches!(next, Some(b'*' | b'/')) {
                        return lexer.try_token_after_comments(target, start, LINE_BREAK);
                    }
                    let (tag, end) = if next == Some(b'=') {
                        (TokenTag::SlashAssign, start + 2)
                    } else {
                        (TokenTag::Slash, start + 1)
                    };
                    lexer.cursor = end;
                    *target = Token::new(start, end, tag, flags);
                }
                FastClass::Slow | FastClass::Identifier | FastClass::Punctuation => return false,
            }
            lexer.handle_fast_token(*target);
            true
        }

        cold_class_token::<C, LINE_BREAK>(self, target, start, byte, class, flags)
    }

    /// Reads an ASCII identifier or keyword at `start`. Identifier, string, and
    /// extended operator scans need more registers than the other fast paths, so
    /// they are tail-called to keep callee-saved register saves out of
    /// [`Self::try_next_token`].
    #[inline(never)]
    fn try_identifier_token<const LINE_BREAK: bool>(
        &mut self,
        target: &mut Token,
        start: u32,
    ) -> bool {
        let flags = fast_token_flags(LINE_BREAK);
        if !self.scan_ascii_identifier(start, flags, target) {
            return false;
        }
        self.handle_fast_token(*target);
        true
    }

    /// Reads an operator at `start` whose second byte, `c1`, can extend it. See
    /// [`Self::try_identifier_token`].
    #[inline(never)]
    fn try_operator_token<const LINE_BREAK: bool>(
        &mut self,
        target: &mut Token,
        start: u32,
        c0: u8,
        c1: u8,
    ) -> bool {
        // HTML comments still need the trivia scanner; `<` can start `<!--` and
        // `-` can start `-->`.
        if c0 == b'<' && self.source[start as usize..].starts_with(b"<!--") {
            return false;
        }
        if c0 == b'-' && self.source[start as usize..].starts_with(b"-->") {
            return false;
        }
        self.cursor = start;
        self.state.token_flags = fast_token_flags(LINE_BREAK);
        *target = self.scan_punctuation_from(c0, c1);
        self.handle_fast_token(*target);
        true
    }

    /// Reads a string literal without escapes at `start`. See [`Self::try_identifier_token`].
    #[inline(never)]
    fn try_string_token<const LINE_BREAK: bool>(
        &mut self,
        target: &mut Token,
        start: u32,
        quote: u8,
    ) -> bool {
        debug_assert_eq!(self.source[start as usize], quote);
        let body = start as usize + 1;
        let rest = &self.source[body..];
        // Escapes and unterminated strings still need the full string scanner.
        let Some(offset) = memchr4(quote, b'\\', b'\n', b'\r', rest) else {
            return false;
        };
        if rest[offset] != quote {
            return false;
        }
        let end = (body + offset) as u32 + 1;
        self.cursor = end;
        *target = Token::new(
            start,
            end,
            TokenTag::StringLiteral,
            fast_token_flags(LINE_BREAK),
        );
        self.handle_fast_token(*target);
        true
    }

    /// Skips the comments at `start` with the spaces, tabs, and line feeds around them, and reads
    /// the token after them with the fast path. `line_break` tells whether a line break precedes
    /// `start`. Comments are recorded and attached as the trivia scanner does. On failure, the
    /// cursor and the comments are unchanged.
    #[inline(never)]
    fn try_token_after_comments(
        &mut self,
        target: &mut Token,
        start: u32,
        line_break: bool,
    ) -> bool {
        // Whether a comment trails the previous token depends on its tag, and an `Eof` target
        // can be a placeholder.
        let previous = target.tag();
        if previous == TokenTag::Eof {
            return false;
        }
        let first_comment = self.comments.len();
        debug_assert_eq!(self.processed_comments, first_comment);
        let read = match self.skip_comments(start as usize, previous, line_break) {
            Some((pos, byte, line_break)) => {
                for comment in &mut self.comments[first_comment..] {
                    if comment.position == CommentPosition::Leading {
                        comment.attached_to = pos;
                    }
                }
                self.processed_comments = self.comments.len();
                if line_break {
                    self.try_next_token_at::<true>(target, pos, byte)
                } else {
                    self.try_next_token_at::<false>(target, pos, byte)
                }
            }
            None => false,
        };
        if !read {
            self.comments.truncate(first_comment);
            self.processed_comments = first_comment;
        }
        read
    }

    /// Records the comments from `pos`, where a comment starts, and skips them with the spaces,
    /// tabs, and line feeds between them. Returns the position and value of the next byte and
    /// whether a line break precedes it, or `None` when the trivia scanner must read the rest.
    #[inline]
    fn skip_comments(
        &mut self,
        mut pos: usize,
        previous: TokenTag,
        mut line_break: bool,
    ) -> Option<(u32, u8, bool)> {
        let src = self.source;
        loop {
            let start = pos as u32;
            if src[pos + 1] == b'*' {
                let had_line_break = line_break;
                pos = block_comment_end(src, pos + 2, &mut line_break)?;
                let trailing = !had_line_break
                    && (src.get(pos) == Some(&b';') || previous.can_have_trailing_comment());
                self.push_comment(CommentKind::Block, start, pos as u32, trailing);
            } else {
                pos = line_comment_end(src, pos + 2);
                // Other line terminators need the trivia scanner.
                if src.get(pos) != Some(&b'\n') {
                    return None;
                }
                let trailing = !line_break && previous.can_have_trailing_line_comment();
                self.push_comment(CommentKind::Line, start, pos as u32, trailing);
            }

            let byte = loop {
                let byte = *src.get(pos)?;
                match byte {
                    b' ' | b'\t' => pos += 1,
                    b'\n' => {
                        line_break = true;
                        let (next, byte) = self.skip_line_feed_indentation(pos as u32)?;
                        pos = next as usize;
                        break byte;
                    }
                    _ => break byte,
                }
            };
            if byte != b'/' || !matches!(src.get(pos + 1), Some(b'*' | b'/')) {
                return Some((pos as u32, byte, line_break));
            }
        }
    }

    /// Reads common tokens inside a JSX tag: names, `=` before a value, `>`,
    /// `/`, `{`, and attribute strings. On failure, the cursor is unchanged.
    fn try_next_jsx_tag_token(&mut self, target: &mut Token) -> bool {
        let Some((start, byte, line_break)) = self.jsx_token_start() else {
            return false;
        };
        let src = self.source;
        let (tag, end) = match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => {
                let Some(end) = self.identifiers.scan_jsx_end(src, start as u32) else {
                    return false;
                };
                (TokenTag::JsxIdentifier, end as usize)
            }
            b'>' => (TokenTag::GreaterThan, start + 1),
            b'{' => (TokenTag::LeftBrace, start + 1),
            b'=' if !matches!(src.get(start + 1), Some(b'=' | b'>')) => {
                (TokenTag::Assign, start + 1)
            }
            // Comments and `/=` need the full scanner.
            b'/' if !matches!(src.get(start + 1), None | Some(b'/' | b'*' | b'=')) => {
                (TokenTag::Slash, start + 1)
            }
            b'"' | b'\'' => {
                let Some(offset) = memchr(byte, &src[start + 1..]) else {
                    return false;
                };
                (TokenTag::StringLiteral, start + offset + 2)
            }
            _ => return false,
        };

        self.finish_fast_jsx_token(target, tag, start, end, line_break);
        true
    }

    #[inline]
    fn jsx_token_start(&self) -> Option<(usize, u8, bool)> {
        let mut start = self.cursor;
        let mut byte = *self.source.get(start as usize)?;
        while matches!(byte, b' ' | b'\t') {
            start += 1;
            byte = *self.source.get(start as usize)?;
        }
        let line_break = byte == b'\n';
        if line_break {
            (start, byte) = self.skip_line_feed_indentation(start)?;
        }
        Some((start as usize, byte, line_break))
    }

    #[inline]
    fn finish_fast_jsx_token(
        &mut self,
        target: &mut Token,
        tag: TokenTag,
        start: usize,
        end: usize,
        line_break: bool,
    ) {
        self.cursor = end as u32;
        *target = Token::new(start as u32, end as u32, tag, fast_token_flags(line_break));
        self.handle_fast_token(*target);
    }

    /// Skips a line feed, blank lines, and space or tab indentation. Returns the
    /// position and value of the next byte, or `None` at the end of the source.
    ///
    /// AArch64 scans space runs eight bytes at a time. Other targets classify spaces, tabs,
    /// and line feeds together in 16-byte SIMD batches.
    #[inline]
    fn skip_line_feed_indentation(&self, line_feed: u32) -> Option<(u32, u8)> {
        let mut start = line_feed as usize + 1;
        #[cfg(target_arch = "aarch64")]
        if self.source.get(start) == Some(&b' ') {
            // Skip a run of spaces eight bytes at a time. The first byte that differs from a
            // space ends the run, wherever it falls in the word.
            while let Some(word) = self.source.get(start..start + 8) {
                let differing =
                    u64::from_le_bytes(word.try_into().unwrap()) ^ 0x2020_2020_2020_2020;
                start += (differing.trailing_zeros() / 8) as usize;
                if differing != 0 {
                    break;
                }
            }
        } else if self.source.get(start) == Some(&b'\t') {
            #[cold]
            fn skip_tab_indentation(source: &[u8], mut start: usize) -> usize {
                while let Some(word) = source.get(start..start + 8) {
                    let differing =
                        u64::from_le_bytes(word.try_into().unwrap()) ^ 0x0909_0909_0909_0909;
                    start += (differing.trailing_zeros() / 8) as usize;
                    if differing != 0 {
                        break;
                    }
                }
                start
            }
            start = skip_tab_indentation(self.source, start);
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            /// Bytes one [`u8x16`] batch covers.
            const BATCH_SIZE: usize = 16;

            while let Some(chunk) = self.source.get(start..start + BATCH_SIZE) {
                let chunk: &[u8; BATCH_SIZE] = chunk.try_into().unwrap();
                let bytes = u8x16::from_array(*chunk);
                let skipped = bytes.simd_eq(u8x16::splat(b' '))
                    | (bytes.simd_eq(u8x16::splat(b'\t')) | bytes.simd_eq(u8x16::splat(b'\n')));
                if let Some(lane) = (!skipped).first_set() {
                    return Some(((start + lane) as u32, chunk[lane]));
                }
                start += BATCH_SIZE;
            }
        }
        while matches!(self.source.get(start), Some(b' ' | b'\t' | b'\n')) {
            start += 1;
        }
        let byte = *self.source.get(start)?;
        Some((start as u32, byte))
    }

    /// Scans an ASCII identifier or keyword and builds its token with `flags`.
    #[inline(always)]
    fn scan_ascii_identifier(&mut self, start: u32, flags: u8, target: &mut Token) -> bool {
        let Some((pos, tag)) = self.identifiers.scan(self.source, start) else {
            return false;
        };
        self.cursor = pos;
        *target = Token::new(start, pos, tag, flags);
        true
    }

    /// Scans a decimal integer without a fraction, exponent, separator,
    /// suffix, or legacy octal digits. Other numbers use [`Self::scan_number`].
    /// `byte` is the digit at `start`.
    #[inline]
    fn scan_decimal_integer(
        &mut self,
        start: u32,
        byte: u8,
        flags: u8,
        target: &mut Token,
    ) -> bool {
        debug_assert_eq!(self.source[start as usize], byte);
        let mut end = start as usize + 1;
        if byte != b'0' {
            while self.source.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
            }
        }
        if let Some(&next) = self.source.get(end)
            && (is_identifier_byte(next) || next == b'.')
        {
            return false;
        }
        self.cursor = end as u32;
        *target = Token::new(start, end as u32, TokenTag::NumericLiteral, flags);
        true
    }

    #[inline]
    fn read_next_token(&mut self, target: &mut Token) -> Result<(), LexicalError> {
        debug_assert!((self.cursor as usize) <= self.source.len());
        if target.tag() != TokenTag::Eof {
            self.state.previous_token_tag = Some(target.tag());
        }
        self.clear_token_flags();
        self.skip_ws_and_comments()?;

        if (self.cursor as usize) >= self.source.len() {
            *target = self.create_token(TokenTag::Eof, self.cursor, self.cursor);
            return Ok(());
        }

        let current_char = self.source[self.cursor as usize];
        if is_ident_start_ascii(current_char) {
            if self.scan_ascii_identifier(self.cursor, self.state.token_flags, target) {
                self.clear_token_flags();
            } else {
                *target = self.scan_identifier_or_keyword(false)?;
            }
            return Ok(());
        }

        let token = match current_char {
            b'+' | b'*' | b'-' | b'!' | b'<' | b'>' | b'=' | b'|' | b'&' | b'^' | b'%' | b'/'
            | b'?' => self.scan_punctuation(),
            b'.' => self.scan_dot()?,
            b'0'..=b'9' => self.scan_number()?,
            b'"' | b'\'' => self.scan_string()?,
            b'`' => self.scan_template_literal()?,
            b'~' | b'(' | b')' | b'{' | b'[' | b']' | b';' | b',' | b':' | b'@' => {
                self.scan_simple_punctuation()
            }
            b'}' => self.handle_right_brace(),
            _ => self.scan_identifier_or_keyword(false)?,
        };
        *target = token;
        Ok(())
    }

    #[cold]
    fn read_next_jsx_tag_token(&mut self, target: &mut Token) -> Result<(), LexicalError> {
        if target.tag() != TokenTag::Eof {
            self.state.previous_token_tag = Some(target.tag());
        }
        self.clear_token_flags();
        self.skip_ws_and_comments()?;

        if (self.cursor as usize) >= self.source.len() {
            *target = self.create_token(TokenTag::Eof, self.cursor, self.cursor);
            return Ok(());
        }

        *target = match self.source[self.cursor as usize] {
            // A `>` inside a JSX tag never combines with the following token.
            b'>' => {
                let start = self.cursor;
                self.punc_token(1, TokenTag::GreaterThan, start)
            }
            b'"' | b'\'' => self.scan_jsx_string()?,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' | b'\\' | 0x80..=0xff => {
                self.scan_identifier_or_keyword(true)?
            }
            b'+' | b'*' | b'-' | b'!' | b'<' | b'=' | b'|' | b'&' | b'^' | b'%' | b'/' | b'?' => {
                self.scan_punctuation()
            }
            b'.' => self.scan_dot()?,
            b'0'..=b'9' => self.scan_number()?,
            b'`' => self.scan_template_literal()?,
            b'~' | b'(' | b')' | b'{' | b'[' | b']' | b';' | b',' | b':' | b'@' => {
                self.scan_simple_punctuation()
            }
            b'}' => self.handle_right_brace(),
            _ => self.scan_identifier_or_keyword(true)?,
        };
        Ok(())
    }

    // Expose constant `mode` values so token collection can specialize the update.
    #[inline]
    pub(crate) fn handle_token(&mut self, token: Token, mode: HandleTokenMode) {
        if self.config.tokens() {
            match mode {
                HandleTokenMode::Append => self.tokens.push(token),
                HandleTokenMode::Replace => {
                    if let Some(last_token) = self.tokens.last_mut() {
                        *last_token = token;
                    }
                }
            }
        }

        if self.processed_comments < self.comments.len() {
            self.attach_pending_comments(token);
        }
        self.state.previous_token_tag = Some(token.tag());
    }

    /// Records a token read by a fast path. Fast paths never skip comments,
    /// and the scanner that does attaches its comments to the token it reads.
    #[inline]
    fn handle_fast_token(&mut self, token: Token) {
        debug_assert_eq!(self.processed_comments, self.comments.len());
        if self.config.tokens() {
            self.tokens.push(token);
        }
    }

    /// Restores a compound token removed by a failed speculative rescan.
    #[inline]
    pub(crate) fn rewrite_last_collected_token(&mut self, token: Token) {
        if self.config.tokens() {
            if let Some(last) = self.tokens.last_mut() {
                debug_assert_eq!(last.start(), token.start());
                *last = token;
            } else {
                debug_assert!(!self.config.tokens());
            }
        }
    }

    #[inline]
    pub(crate) fn rewind_module_mode_errors(&mut self, cursor: u32) {
        if self
            .module_mode_errors
            .last()
            .is_some_and(|span| span.start >= cursor)
        {
            let len = self
                .module_mode_errors
                .partition_point(|span| span.start < cursor);
            self.module_mode_errors.truncate(len);
        }
    }

    #[inline]
    fn scan_simple_punctuation(&mut self) -> Token {
        debug_assert!((self.cursor as usize) < self.source.len());
        let start = self.cursor;
        let tag = SIMPLE_PUNCT_TAG[self.source[self.cursor as usize] as usize];
        debug_assert_ne!(tag, TokenTag::Eof);
        self.cursor += 1;
        self.create_token(tag, start, self.cursor)
    }

    fn handle_right_brace(&mut self) -> Token {
        debug_assert_eq!(self.source[self.cursor as usize], b'}');
        let start = self.cursor;
        self.cursor += 1;
        self.create_token(TokenTag::RightBrace, start, self.cursor)
    }

    fn scan_dot(&mut self) -> Result<Token, LexicalError> {
        debug_assert_eq!(self.source[self.cursor as usize], b'.');
        let start = self.cursor;
        let c1 = self.peek(1);
        let c2 = self.peek(2);
        if c1.is_ascii_digit() {
            return self.scan_number();
        }
        if c1 == b'.' && c2 == b'.' {
            return Ok(self.punc_token(3, TokenTag::Spread, start));
        }
        Ok(self.punc_token(1, TokenTag::Dot, start))
    }

    fn scan_string(&mut self) -> Result<Token, LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        let start = self.cursor;
        let quote = self.source[start as usize];
        debug_assert!(quote == b'"' || quote == b'\'');
        let mut pos = self.cursor + 1;

        while (pos as usize) < self.source.len() {
            let rest = &self.source[pos as usize..];
            let Some(offset) = memchr4(quote, b'\\', b'\n', b'\r', rest) else {
                pos = self.source.len() as u32;
                break;
            };
            pos += offset as u32;
            let byte = rest[offset];
            if byte == quote {
                pos += 1;
                self.cursor = pos;
                return Ok(self.create_token(TokenTag::StringLiteral, start, pos));
            }
            self.cursor = pos;
            if byte == b'\\' {
                self.consume_escape(EscapeContext::String)?;
                pos = self.cursor;
            } else {
                return Err(LexicalError::UnterminatedString);
            }
        }

        self.cursor = pos;
        Err(LexicalError::UnterminatedString)
    }

    fn scan_jsx_string(&mut self) -> Result<Token, LexicalError> {
        let start = self.cursor;
        let quote = self.source[start as usize];
        debug_assert!(quote == b'"' || quote == b'\'');
        let content = &self.source[start as usize + 1..];
        if self.decode_jsx_html_entities {
            if let Some(offset) = memchr2(quote, b'&', content) {
                if content[offset] == quote {
                    self.cursor = start + offset as u32 + 2;
                    return Ok(self.create_token(TokenTag::StringLiteral, start, self.cursor));
                }
                if let Some(end_offset) = memchr(quote, &content[offset + 1..]) {
                    self.cursor = start + offset as u32 + 1 + end_offset as u32 + 2;
                    self.set_token_flag(TokenFlag::Escaped);
                    return Ok(self.create_token(TokenTag::StringLiteral, start, self.cursor));
                }
            }
        } else if let Some(offset) = memchr(quote, content) {
            self.cursor = start + offset as u32 + 2;
            return Ok(self.create_token(TokenTag::StringLiteral, start, self.cursor));
        }
        self.cursor = self.source.len() as u32;
        Err(LexicalError::UnterminatedString)
    }

    fn scan_template_literal(&mut self) -> Result<Token, LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        debug_assert_eq!(self.source[self.cursor as usize], b'`');
        let start = self.cursor;
        self.cursor += 1;

        self.scan_template_segment(
            start,
            TokenTag::NoSubstitutionTemplate,
            TokenTag::TemplateHead,
        )
    }

    fn scan_template_segment(
        &mut self,
        start: u32,
        tail_tag: TokenTag,
        middle_tag: TokenTag,
    ) -> Result<Token, LexicalError> {
        loop {
            let cursor = self.cursor as usize;
            let source = &self.source[cursor..];
            let special = memchr3(b'\\', b'`', b'$', source);
            let plain_len = special.unwrap_or(source.len());
            let has_carriage_return = !self.has_token_flag(TokenFlag::Escaped)
                && memchr(b'\r', &source[..plain_len]).is_some();

            self.cursor += plain_len as u32;
            if has_carriage_return {
                self.set_token_flag(TokenFlag::Escaped);
            }

            let Some(_) = special else {
                return Err(LexicalError::NonTerminatedTemplateLiteral);
            };

            match self.source[self.cursor as usize] {
                b'\\' => self.consume_escape(EscapeContext::Template)?,
                b'`' => {
                    self.cursor += 1;
                    return Ok(self.create_token(tail_tag, start, self.cursor));
                }
                b'$' if self.peek(1) == b'{' => {
                    self.cursor += 2;
                    return Ok(self.create_token(middle_tag, start, self.cursor));
                }
                b'$' => self.cursor += 1,
                _ => unreachable!(),
            }
        }
    }

    // Inline `context` to eliminate the branch
    #[inline(always)]
    fn consume_escape(&mut self, context: EscapeContext) -> Result<(), LexicalError> {
        if matches!(
            self.source.get(self.cursor as usize + 1),
            Some(b'\\' | b'"' | b'\'' | b'n' | b'r' | b't' | b'b' | b'f' | b'v')
        ) {
            self.set_token_flag(TokenFlag::Escaped);
            self.cursor += 2;
            return Ok(());
        }
        if context == EscapeContext::Template {
            match self.consume_escape_impl(context) {
                Ok(()) => Ok(()),
                Err(_) => {
                    self.set_token_flag(TokenFlag::InvalidEscape);
                    if (self.cursor as usize) < self.source.len() {
                        self.cursor += 1;
                    }
                    Ok(())
                }
            }
        } else {
            self.consume_escape_impl(context)
        }
    }

    fn consume_escape_impl(&mut self, context: EscapeContext) -> Result<(), LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        debug_assert_eq!(self.source[self.cursor as usize], b'\\');
        self.cursor += 1;
        self.set_token_flag(TokenFlag::Escaped);

        if (self.cursor as usize) >= self.source.len() {
            return Err(LexicalError::UnterminatedString);
        }

        match self.source[self.cursor as usize] {
            b'0' => {
                let c1 = self.peek(1);
                if !c1.is_ascii_digit() {
                    self.cursor += 1;
                    return Ok(());
                }
                if context == EscapeContext::Template {
                    return Err(LexicalError::InvalidOctalEscape);
                }
                self.consume_octal()
            }
            b'x' => self.consume_hex(),
            b'u' => {
                let cp = self.consume_unicode_escape(ConsumeUnicodeContext::Normal)?;
                if is_surrogate_codepoint(cp) {
                    let is_high_paired = is_utf16_high_surrogate(cp)
                        && self.peek(0) == b'\\'
                        && self.peek(1) == b'u';
                    if is_high_paired {
                        self.cursor += 1;
                        let next_cp = self.consume_unicode_escape(ConsumeUnicodeContext::Normal)?;
                        if !(0xDC00..=0xDFFF).contains(&next_cp) {
                            self.set_token_flag(TokenFlag::LoneSurrogates);
                        }
                    } else {
                        self.set_token_flag(TokenFlag::LoneSurrogates);
                    }
                }
                Ok(())
            }
            b'1'..=b'7' => {
                if context == EscapeContext::Template {
                    return Err(LexicalError::InvalidOctalEscape);
                }
                self.consume_octal()
            }
            b'8' | b'9' => {
                if context == EscapeContext::Template {
                    return Err(LexicalError::InvalidOctalEscape);
                }
                self.cursor += 1;
                Ok(())
            }
            b'\n' => {
                self.cursor += 1;
                Ok(())
            }
            b'\r' => {
                self.cursor += 1;
                if (self.cursor as usize) < self.source.len()
                    && self.source[self.cursor as usize] == b'\n'
                {
                    self.cursor += 1;
                }
                Ok(())
            }
            _ => {
                let us_len = unicode_separator_len(self.source, self.cursor as usize);
                if us_len > 0 {
                    self.cursor += u32::from(us_len);
                    return Ok(());
                }
                self.cursor += 1;
                Ok(())
            }
        }
    }

    fn consume_octal(&mut self) -> Result<(), LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        let result = parse_octal(self.source, self.cursor as usize);
        if result.end == self.cursor as usize {
            return Err(LexicalError::InvalidOctalEscape);
        }
        self.cursor = result.end as u32;
        Ok(())
    }

    fn consume_hex(&mut self) -> Result<(), LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        if let Some(parsed) = parse_hex2(self.source, self.cursor as usize + 1) {
            self.cursor = parsed.end as u32;
            Ok(())
        } else {
            Err(LexicalError::InvalidHexEscape)
        }
    }

    // Inline `consume_unicode_escape` to eliminate the branches
    #[inline(always)]
    fn consume_unicode_escape(
        &mut self,
        context: ConsumeUnicodeContext,
    ) -> Result<u32, LexicalError> {
        if (self.cursor as usize) >= self.source.len() || self.source[self.cursor as usize] != b'u'
        {
            return Err(LexicalError::InvalidUnicodeEscape);
        }
        self.set_token_flag(TokenFlag::Escaped);
        let parsed = parse_unicode_escape(self.source, self.cursor as usize + 1)
            .ok_or(LexicalError::InvalidUnicodeEscape)?;
        match context {
            ConsumeUnicodeContext::IdentifierStart => {
                if !can_start_id(parsed.value.to_u32()) {
                    return Err(LexicalError::InvalidIdentifierStart);
                }
            }
            ConsumeUnicodeContext::IdentifierContinue => {
                if !can_continue_id(parsed.value.to_u32()) {
                    return Err(LexicalError::InvalidIdentifierContinue);
                }
            }
            ConsumeUnicodeContext::Normal => {}
        }
        self.cursor = parsed.end as u32;
        Ok(parsed.value.to_u32())
    }

    fn scan_number(&mut self) -> Result<Token, LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        let lead = self.source[self.cursor as usize];
        debug_assert!(lead == b'.' || lead.is_ascii_digit());

        let start = self.cursor;
        let mut tag = TokenTag::NumericLiteral;
        let mut has_decimal_or_exponent = false;
        let mut is_leading_zero = false;

        if self.peek(0) == b'0' {
            self.cursor += 1;

            match self.peek(0) {
                b'x' | b'X' => {
                    tag = TokenTag::HexLiteral;
                    self.cursor += 1;
                    let digits_start = self.cursor;
                    self.consume_hex_digits()?;
                    if self.cursor == digits_start {
                        return Err(LexicalError::InvalidHexLiteral);
                    }
                }
                b'o' | b'O' => {
                    tag = TokenTag::OctalLiteral;
                    self.cursor += 1;
                    let digits_start = self.cursor;
                    self.consume_octal_digits()?;
                    if self.cursor == digits_start {
                        return Err(LexicalError::InvalidOctalLiteralDigit);
                    }
                }
                b'b' | b'B' => {
                    tag = TokenTag::BinaryLiteral;
                    self.cursor += 1;
                    let digits_start = self.cursor;
                    self.consume_binary_digits()?;
                    if self.cursor == digits_start {
                        return Err(LexicalError::InvalidBinaryLiteral);
                    }
                }
                b'0'..=b'9' => {
                    is_leading_zero = true;
                    let mut is_legacy_octal = true;
                    while (self.cursor as usize) < self.source.len() {
                        let c = self.source[self.cursor as usize];
                        if c.is_ascii_digit() {
                            if c >= b'8' {
                                is_legacy_octal = false;
                            }
                            self.cursor += 1;
                        } else {
                            break;
                        }
                    }
                    tag = if is_legacy_octal {
                        TokenTag::OctalLiteral
                    } else {
                        TokenTag::NumericLiteral
                    };
                }
                _ => {}
            }
        } else if lead != b'.' {
            self.consume_digit_groups(|byte| byte.is_ascii_digit())?;
        }

        if tag == TokenTag::NumericLiteral && self.peek(0) == b'.' {
            let next = self.peek(1);
            self.cursor += 1;
            if next == b'_' {
                return Err(LexicalError::NumericSeparatorMisuse);
            }
            has_decimal_or_exponent = true;
            if next.is_ascii_digit() {
                self.consume_digit_groups(|byte| byte.is_ascii_digit())?;
            }
        }

        if tag == TokenTag::NumericLiteral {
            let exp = self.peek(0);
            if exp == b'e' || exp == b'E' {
                has_decimal_or_exponent = true;
                self.consume_exponent()?;
            }
        }

        if !is_leading_zero && self.peek(0) == b'n' {
            if has_decimal_or_exponent {
                return Err(LexicalError::InvalidBigIntSuffix);
            }
            self.cursor += 1;
            tag = TokenTag::BigIntLiteral;
        }

        let c = self.peek(0);
        if is_ident_start_ascii(c) || c == b'\\' {
            return Err(LexicalError::IdentifierAfterNumericLiteral);
        }
        debug_assert!(self.cursor > start);
        Ok(self.create_token(tag, start, self.cursor))
    }

    fn consume_digits(&mut self, is_digit: impl Fn(u8) -> bool) -> Result<(), LexicalError> {
        let first = self.peek(0);
        if is_digit(first) {
            self.consume_digit_groups(is_digit)
        } else if first == b'_' {
            Err(LexicalError::NumericSeparatorMisuse)
        } else {
            Ok(())
        }
    }

    /// Consumes digits and separators starting at a digit already checked by the caller.
    fn consume_digit_groups(&mut self, is_digit: impl Fn(u8) -> bool) -> Result<(), LexicalError> {
        loop {
            self.cursor += 1;
            while (self.cursor as usize) < self.source.len()
                && is_digit(self.source[self.cursor as usize])
            {
                self.cursor += 1;
            }
            if self.peek(0) != b'_' {
                return Ok(());
            }
            let next = self.peek(1);
            if !is_digit(next) {
                if next == b'_' {
                    self.cursor += 1;
                    return Err(LexicalError::ConsecutiveNumericSeparators);
                }
                return Err(LexicalError::NumericSeparatorMisuse);
            }
            self.cursor += 1;
        }
    }

    fn consume_decimal_digits(&mut self) -> Result<(), LexicalError> {
        self.consume_digits(|c| c.is_ascii_digit())
    }

    fn consume_hex_digits(&mut self) -> Result<(), LexicalError> {
        self.consume_digits(|c| c.is_ascii_hexdigit())
    }

    fn consume_octal_digits(&mut self) -> Result<(), LexicalError> {
        self.consume_digits(super::util::is_octal_digit)
    }

    fn consume_binary_digits(&mut self) -> Result<(), LexicalError> {
        self.consume_digits(|c| c == b'0' || c == b'1')
    }

    fn consume_exponent(&mut self) -> Result<(), LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());
        debug_assert!(
            self.source[self.cursor as usize] == b'e' || self.source[self.cursor as usize] == b'E'
        );

        self.cursor += 1;

        let c = self.peek(0);
        if c == b'+' || c == b'-' {
            self.cursor += 1;
        }

        let exp_start = self.cursor;
        self.consume_decimal_digits()?;

        if self.cursor == exp_start {
            return Err(LexicalError::InvalidExponentPart);
        }
        Ok(())
    }

    fn scan_identifier_body(&mut self, is_jsx_tag: bool) -> Result<bool, LexicalError> {
        debug_assert!((self.cursor as usize) <= self.source.len());

        let mut has_escape = false;
        let src = self.source;
        let mut pos = self.cursor as usize;
        let entry_pos = pos;

        loop {
            while pos < src.len()
                && if is_jsx_tag {
                    let byte = src[pos];
                    is_ident_continue_ascii(byte) || byte == b'-'
                } else {
                    is_ident_continue_ascii(src[pos])
                }
            {
                pos += 1;
            }

            if pos >= src.len() {
                break;
            }

            let c = src[pos];

            if c == b'\\' {
                if is_jsx_tag {
                    self.cursor = pos as u32;
                    return Err(LexicalError::JsxIdentifierCannotContainEscapes);
                }

                has_escape = true;
                self.cursor = pos as u32 + 1;
                self.consume_unicode_escape(ConsumeUnicodeContext::IdentifierContinue)?;

                pos = self.cursor as usize;
                continue;
            }

            if c >= 0x80 {
                self.cursor = pos as u32;
                let cp = code_point_at(src, pos).map_err(|_| LexicalError::InvalidUtf8)?;

                if can_continue_id(cp.value.to_u32()) {
                    pos += cp.len as usize;
                    continue;
                }
            }

            break;
        }

        debug_assert!(pos >= entry_pos);
        self.cursor = pos as u32;
        Ok(has_escape)
    }

    fn scan_identifier_or_keyword(&mut self, is_jsx_tag: bool) -> Result<Token, LexicalError> {
        debug_assert!((self.cursor as usize) < self.source.len());

        let start = self.cursor;
        let mut has_escape = false;
        let is_private = self.peek(0) == b'#';

        if is_private {
            self.cursor += 1;
        }

        let first_char = self.peek(0);

        if first_char.is_ascii() {
            if first_char == b'\\' {
                if is_jsx_tag {
                    return Err(LexicalError::JsxIdentifierCannotStartWithBackslash);
                }

                has_escape = true;
                self.cursor += 1;
                self.consume_unicode_escape(ConsumeUnicodeContext::IdentifierStart)?;
            } else {
                if !is_ident_start_ascii(first_char) {
                    return Err(LexicalError::InvalidIdentifierStart);
                }
                self.cursor += 1;
            }

            let body_has_escape = self.scan_identifier_body(is_jsx_tag)?;
            has_escape = has_escape || body_has_escape;
        } else {
            let c_cp = code_point_at(self.source, self.cursor as usize)
                .map_err(|_| LexicalError::InvalidUtf8)?;

            if !can_start_id(c_cp.value.to_u32()) {
                return Err(LexicalError::InvalidIdentifierStart);
            }

            self.cursor += u32::from(c_cp.len);
            has_escape = self.scan_identifier_body(is_jsx_tag)?;
        }

        debug_assert!(self.cursor > start);
        let lexeme = &self.source[start as usize..self.cursor as usize];

        let tag = if is_jsx_tag {
            TokenTag::JsxIdentifier
        } else if is_private {
            TokenTag::PrivateIdentifier
        } else if has_escape {
            get_escaped_keyword_type(lexeme)
        } else {
            get_keyword_type(lexeme)
        };

        Ok(self.create_token(tag, start, self.cursor))
    }

    #[inline(always)]
    fn scan_punctuation(&mut self) -> Token {
        debug_assert!((self.cursor as usize) < self.source.len());
        let c0 = self.source[self.cursor as usize];
        let c1 = self.peek(1);
        self.scan_punctuation_from(c0, c1)
    }

    /// Scans an operator from its first two bytes, with [`Self::cursor`] at the first.
    #[inline(always)]
    fn scan_punctuation_from(&mut self, c0: u8, c1: u8) -> Token {
        let start = self.cursor;

        match c0 {
            b'+' => match c1 {
                b'+' => self.punc_token(2, TokenTag::Increment, start),
                b'=' => self.punc_token(2, TokenTag::PlusAssign, start),
                _ => self.punc_token(1, TokenTag::Plus, start),
            },
            b'-' => match c1 {
                b'-' => self.punc_token(2, TokenTag::Decrement, start),
                b'=' => self.punc_token(2, TokenTag::MinusAssign, start),
                _ => self.punc_token(1, TokenTag::Minus, start),
            },
            b'*' if c1 == b'*' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::ExponentAssign, start)
            }
            b'*' => match c1 {
                b'*' => self.punc_token(2, TokenTag::Exponent, start),
                b'=' => self.punc_token(2, TokenTag::StarAssign, start),
                _ => self.punc_token(1, TokenTag::Star, start),
            },
            b'/' if c1 == b'=' => self.punc_token(2, TokenTag::SlashAssign, start),
            b'/' => self.punc_token(1, TokenTag::Slash, start),
            b'%' => match c1 {
                b'=' => self.punc_token(2, TokenTag::PercentAssign, start),
                _ => self.punc_token(1, TokenTag::Percent, start),
            },
            b'<' if c1 == b'<' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::LeftShiftAssign, start)
            }
            b'<' => match c1 {
                b'<' => self.punc_token(2, TokenTag::LeftShift, start),
                b'=' => self.punc_token(2, TokenTag::LessThanEqual, start),
                _ => self.punc_token(1, TokenTag::LessThan, start),
            },
            b'>' if c1 == b'>' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::RightShiftAssign, start)
            }
            b'>' if c1 == b'>' && self.peek(2) == b'>' && self.peek(3) == b'=' => {
                self.punc_token(4, TokenTag::UnsignedRightShiftAssign, start)
            }
            b'>' if c1 == b'>' && self.peek(2) == b'>' => {
                self.punc_token(3, TokenTag::UnsignedRightShift, start)
            }
            b'>' => match c1 {
                b'>' => self.punc_token(2, TokenTag::RightShift, start),
                b'=' => self.punc_token(2, TokenTag::GreaterThanEqual, start),
                _ => self.punc_token(1, TokenTag::GreaterThan, start),
            },
            b'=' if c1 == b'=' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::StrictEqual, start)
            }
            b'=' => match c1 {
                b'=' => self.punc_token(2, TokenTag::Equal, start),
                b'>' => self.punc_token(2, TokenTag::Arrow, start),
                _ => self.punc_token(1, TokenTag::Assign, start),
            },
            b'!' if c1 == b'=' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::StrictNotEqual, start)
            }
            b'!' => match c1 {
                b'=' => self.punc_token(2, TokenTag::NotEqual, start),
                _ => self.punc_token(1, TokenTag::LogicalNot, start),
            },
            b'&' if c1 == b'&' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::LogicalAndAssign, start)
            }
            b'&' => match c1 {
                b'&' => self.punc_token(2, TokenTag::LogicalAnd, start),
                b'=' => self.punc_token(2, TokenTag::BitwiseAndAssign, start),
                _ => self.punc_token(1, TokenTag::BitwiseAnd, start),
            },
            b'|' if c1 == b'|' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::LogicalOrAssign, start)
            }
            b'|' => match c1 {
                b'|' => self.punc_token(2, TokenTag::LogicalOr, start),
                b'=' => self.punc_token(2, TokenTag::BitwiseOrAssign, start),
                _ => self.punc_token(1, TokenTag::BitwiseOr, start),
            },
            b'^' => match c1 {
                b'=' => self.punc_token(2, TokenTag::BitwiseXorAssign, start),
                _ => self.punc_token(1, TokenTag::BitwiseXor, start),
            },
            b'?' if c1 == b'?' && self.peek(2) == b'=' => {
                self.punc_token(3, TokenTag::NullishAssign, start)
            }
            b'?' => match c1 {
                b'?' => self.punc_token(2, TokenTag::NullishCoalescing, start),
                b'.' if self.peek(2).is_ascii_digit() => {
                    self.punc_token(1, TokenTag::Question, start)
                }
                b'.' => self.punc_token(2, TokenTag::OptionalChaining, start),
                _ => self.punc_token(1, TokenTag::Question, start),
            },
            _ => unreachable!(),
        }
    }

    #[inline]
    fn punc_token(&mut self, len: u32, tag: TokenTag, start: u32) -> Token {
        debug_assert!(len > 0);
        debug_assert_eq!(start, self.cursor);
        debug_assert!((start + len) as usize <= self.source.len());
        self.cursor += len;
        self.create_token(tag, start, self.cursor)
    }

    #[inline]
    fn peek(&self, offset: u32) -> u8 {
        let idx = (self.cursor + offset) as usize;
        self.source.get(idx).copied().unwrap_or(0)
    }

    #[inline]
    fn set_token_flag(&mut self, flag: TokenFlag) {
        self.state.token_flags |= flag_mask(flag);
    }

    #[inline]
    fn has_token_flag(&self, flag: TokenFlag) -> bool {
        (self.state.token_flags & flag_mask(flag)) != 0
    }

    #[inline]
    fn clear_token_flags(&mut self) {
        self.state.token_flags = 0;
    }

    #[inline]
    fn consume_token_flags(&mut self) -> u8 {
        let flags = self.state.token_flags;
        self.state.token_flags = 0;
        flags
    }

    pub fn rewind_to(&mut self, position: u32) {
        debug_assert!((position as usize) <= self.source.len());
        self.cursor = position;
        self.clear_token_flags();
    }

    pub fn re_scan_template_continuation(
        &mut self,
        right_brace_start: u32,
    ) -> Result<Token, LexicalError> {
        debug_assert!((right_brace_start as usize) < self.source.len());
        debug_assert_eq!(self.source[right_brace_start as usize], b'}');

        self.rewind_to(right_brace_start);

        let start = self.cursor;
        self.cursor += 1;

        self.scan_template_segment(start, TokenTag::TemplateTail, TokenTag::TemplateMiddle)
    }

    pub fn re_scan_greater_than(&mut self, token_start: u32) -> Token {
        debug_assert!((token_start as usize) < self.source.len());
        debug_assert_eq!(self.source[token_start as usize], b'>');
        self.rewind_to(token_start + 1);
        self.create_token(TokenTag::GreaterThan, token_start, token_start + 1)
    }

    pub fn re_scan_less_than(&mut self, token_start: u32) -> Token {
        debug_assert!((token_start as usize) < self.source.len());
        debug_assert_eq!(self.source[token_start as usize], b'<');
        self.rewind_to(token_start + 1);
        self.create_token(TokenTag::LessThan, token_start, token_start + 1)
    }

    pub fn scan_jsx_text(&mut self) -> Token {
        let start = self.cursor;
        let token = match self.source.get(self.cursor as usize).copied() {
            Some(b'<') => {
                self.cursor += 1;
                self.create_token(TokenTag::LessThan, start, self.cursor)
            }
            Some(b'{') => {
                self.cursor += 1;
                self.create_token(TokenTag::LeftBrace, start, self.cursor)
            }
            Some(first) => {
                self.cursor += 1;
                let mut escaped = first == b'&';
                let rest = &self.source[self.cursor as usize..];
                if self.decode_jsx_html_entities && !escaped {
                    if let Some(offset) = memchr3(b'<', b'{', b'&', rest) {
                        self.cursor += offset as u32;
                        if rest[offset] == b'&' {
                            escaped = true;
                            let tail = &self.source[self.cursor as usize + 1..];
                            if let Some(end_offset) = memchr2(b'<', b'{', tail) {
                                self.cursor += 1 + end_offset as u32;
                            } else {
                                self.cursor = self.source.len() as u32;
                            }
                        }
                    } else {
                        self.cursor = self.source.len() as u32;
                    }
                } else if let Some(offset) = memchr2(b'<', b'{', rest) {
                    self.cursor += offset as u32;
                } else {
                    self.cursor = self.source.len() as u32;
                }
                if self.decode_jsx_html_entities && escaped {
                    self.set_token_flag(TokenFlag::Escaped);
                }
                self.create_token(TokenTag::JsxText, start, self.cursor)
            }
            _ => self.create_token(TokenTag::Eof, start, start),
        };
        debug_assert!(self.cursor >= start);
        self.handle_token(token, HandleTokenMode::Append);
        token
    }

    pub fn re_scan_as_regex(
        &mut self,
        slash_token_start: u32,
    ) -> Result<RegexResult, LexicalError> {
        debug_assert!((slash_token_start as usize) < self.source.len());
        debug_assert_eq!(self.source[slash_token_start as usize], b'/');
        self.rewind_to(slash_token_start);

        let start = self.cursor;
        self.cursor += 1;
        let mut in_class = false;

        while (self.cursor as usize) < self.source.len() {
            let c = self.source[self.cursor as usize];
            if self.is_line_terminator(c) {
                return Err(LexicalError::InvalidRegexLineTerminator);
            }

            if c == b'\\' {
                self.cursor += 1;
                if (self.cursor as usize) >= self.source.len() {
                    return Err(LexicalError::UnterminatedRegexLiteral);
                }
                if self.is_line_terminator(self.source[self.cursor as usize]) {
                    return Err(LexicalError::InvalidRegexLineTerminator);
                }
                self.cursor += 1;
                continue;
            }

            if c == b'[' {
                in_class = true;
                self.cursor += 1;
                continue;
            }
            if c == b']' && in_class {
                in_class = false;
                self.cursor += 1;
                continue;
            }
            if c == b'/' && !in_class {
                self.cursor += 1;
                let closing_delimiter_pos = self.cursor;
                // Preserve the full IdentifierPart sequence, including Unicode
                // and escapes. Semantic syntax checks validate the raw flags.
                self.scan_identifier_body(false)?;

                let end = self.cursor;
                return Ok(RegexResult {
                    span: Span { start, end },
                    pattern: Span {
                        start: start + 1,
                        end: closing_delimiter_pos - 1,
                    },
                    flags: Span {
                        start: closing_delimiter_pos,
                        end,
                    },
                });
            }

            self.cursor += 1;
        }

        Err(LexicalError::UnterminatedRegexLiteral)
    }

    #[inline]
    fn is_line_terminator(&self, c: u8) -> bool {
        c == b'\n'
            || c == b'\r'
            || (c == 0xE2 && unicode_separator_len(self.source, self.cursor as usize) > 0)
    }

    #[inline]
    fn skip_ws_and_comments(&mut self) -> Result<(), LexicalError> {
        debug_assert!((self.cursor as usize) <= self.source.len());
        let at_start_of_source = self.cursor == 0;

        loop {
            let src = self.source;
            let mut pos = self.cursor as usize;

            while pos < src.len() {
                match src[pos] {
                    b' ' | b'\t' | 0x0B | 0x0C => pos += 1,
                    b'\n' | b'\r' => {
                        self.set_token_flag(TokenFlag::LineTerminatorBefore);
                        pos += 1;
                    }
                    _ => break,
                }
            }

            self.cursor = pos as u32;
            if pos == src.len() || !matches!(src[pos], b'/' | b'<' | b'-' | 0x80..=0xFF) {
                return Ok(());
            }
            // Scan ordinary comments here to avoid a call per comment. The cold
            // scanner keeps HTML-like comments and non-ASCII whitespace.
            if src[pos] == b'/' {
                match src.get(pos + 1) {
                    Some(b'*') => self.scan_block_comment()?,
                    Some(b'/') => self.scan_line_comment()?,
                    _ => return Ok(()),
                }
            } else if !self.skip_ws_and_comments_slow(at_start_of_source)? {
                return Ok(());
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn skip_ws_and_comments_slow(
        &mut self,
        at_start_of_source: bool,
    ) -> Result<bool, LexicalError> {
        let src = self.source;
        let pos = self.cursor as usize;
        debug_assert!(pos < src.len());

        match src[pos] {
            b'<' => {
                if !self.allow_html_like_comments
                    || pos + 3 >= src.len()
                    || src[pos + 1] != b'!'
                    || src[pos + 2] != b'-'
                    || src[pos + 3] != b'-'
                {
                    return Ok(false);
                }
                self.scan_html_comment()?;
            }
            b'-' => {
                let can_be_html_close_comment =
                    at_start_of_source || self.has_token_flag(TokenFlag::LineTerminatorBefore);
                if !self.allow_html_like_comments
                    || !can_be_html_close_comment
                    || pos + 2 >= src.len()
                    || src[pos + 1] != b'-'
                    || src[pos + 2] != b'>'
                {
                    return Ok(false);
                }
                self.scan_html_close_comment()?;
            }
            0x80..=0xFF => {
                let separator_len = unicode_separator_len(src, pos) as usize;
                if separator_len > 0 {
                    self.set_token_flag(TokenFlag::LineTerminatorBefore);
                    self.cursor += separator_len as u32;
                    return Ok(true);
                }

                let code_point = code_point_at(src, pos).map_err(|_| LexicalError::InvalidUtf8)?;
                if !is_multi_byte_space(code_point.value.to_u32()) {
                    return Ok(false);
                }
                self.cursor += u32::from(code_point.len);
            }
            _ => return Ok(false),
        }

        Ok(true)
    }

    /// Line and HTML-like comments end at a line terminator or at the end of the
    /// source, so [`TokenFlag::LineTerminatorBefore`] records every line break
    /// since the previous token that can precede another comment.
    #[inline]
    fn can_have_trailing_line_comment(&self) -> bool {
        !self.has_token_flag(TokenFlag::LineTerminatorBefore)
            && self
                .state
                .previous_token_tag
                .is_some_and(|tag| tag.can_have_trailing_line_comment())
    }

    #[inline]
    fn can_have_trailing_block_comment(&self, had_line_break: bool, next: u32) -> bool {
        !had_line_break
            && self.state.previous_token_tag.is_some_and(|tag| {
                self.source.get(next as usize) == Some(&b';') || tag.can_have_trailing_comment()
            })
    }

    #[inline]
    fn record_comment(
        &mut self,
        kind: CommentKind,
        start: u32,
        end: u32,
        trailing: bool,
    ) -> Result<(), LexicalError> {
        self.push_comment(kind, start, end, trailing);
        Ok(())
    }

    #[inline]
    fn push_comment(&mut self, kind: CommentKind, start: u32, end: u32, trailing: bool) {
        debug_assert!(start < end);
        debug_assert!((end as usize) <= self.source.len());
        if self.comment_mode == CommentMode::None {
            return;
        }
        // Keep the rest of the trivia after an annotation so the minifier can
        // match it to the following expression across intervening comments.
        if self.comment_mode == CommentMode::Annotations {
            let follows_annotation = self
                .comments
                .last()
                .is_some_and(|previous| previous.span.end > self.state.prev_token_end);
            let annotation = kind == CommentKind::Block
                && matches!(
                    self.source[start as usize + 2..end as usize - 2].trim_ascii(),
                    b"#__PURE__"
                        | b"@__PURE__"
                        | b"#__NOINLINE__"
                        | b"@__NOINLINE__"
                        | b"#__NO_SIDE_EFFECTS__"
                        | b"@__NO_SIDE_EFFECTS__"
                );
            if !annotation && !follows_annotation {
                return;
            }
        }
        let mut comment = Comment::new(Span::new(start, end), kind);
        if trailing {
            comment.position = CommentPosition::Trailing;
            comment.attached_to = self.state.prev_token_end;
            if self.processed_comments == self.comments.len() {
                self.processed_comments += 1;
            }
        } else {
            // Leading marks an unresolved comment in the unprocessed suffix.
            comment.position = CommentPosition::Leading;
        }
        self.comments.push(comment);
    }

    fn attach_pending_comments(&mut self, token: Token) {
        let (position, attached_to) = if token.tag() == TokenTag::Eof {
            cold_path();
            if self.state.prev_token_end == 0 {
                (CommentPosition::Leading, 0)
            } else {
                (CommentPosition::Trailing, self.state.prev_token_end)
            }
        } else {
            (CommentPosition::Leading, token.start())
        };

        for comment in &mut self.comments[self.processed_comments..] {
            if comment.position == CommentPosition::Leading {
                comment.position = position;
                comment.attached_to = attached_to;
            }
        }
        self.processed_comments = self.comments.len();
    }

    fn scan_line_comment(&mut self) -> Result<(), LexicalError> {
        debug_assert!(((self.cursor + 1) as usize) < self.source.len());
        debug_assert_eq!(self.source[self.cursor as usize], b'/');
        debug_assert_eq!(self.source[self.cursor as usize + 1], b'/');
        let start = self.cursor;
        let pos = line_comment_end(self.source, start as usize + 2);
        self.cursor = pos as u32;
        let trailing = self.can_have_trailing_line_comment();
        self.record_comment(CommentKind::Line, start, pos as u32, trailing)
    }

    fn scan_block_comment(&mut self) -> Result<(), LexicalError> {
        debug_assert!(((self.cursor + 1) as usize) < self.source.len());
        debug_assert_eq!(self.source[self.cursor as usize], b'/');
        debug_assert_eq!(self.source[self.cursor as usize + 1], b'*');
        let start = self.cursor;
        let had_line_break = self.has_token_flag(TokenFlag::LineTerminatorBefore);
        let mut line_break = had_line_break;
        let end = block_comment_end(self.source, start as usize + 2, &mut line_break);
        if line_break {
            self.set_token_flag(TokenFlag::LineTerminatorBefore);
        }
        let Some(pos) = end else {
            self.cursor = self.source.len() as u32;
            return Err(LexicalError::UnterminatedMultiLineComment);
        };
        self.cursor = pos as u32;
        let trailing = self.can_have_trailing_block_comment(had_line_break, pos as u32);
        self.record_comment(CommentKind::Block, start, pos as u32, trailing)
    }

    #[cold]
    #[inline(never)]
    fn scan_html_comment(&mut self) -> Result<(), LexicalError> {
        debug_assert!(self.allow_html_like_comments);
        debug_assert!(((self.cursor + 3) as usize) < self.source.len());
        debug_assert_eq!(self.source[self.cursor as usize], b'<');
        debug_assert_eq!(self.source[self.cursor as usize + 1], b'!');
        let start = self.cursor;
        let trailing = self.can_have_trailing_line_comment();
        self.cursor += 4;
        while (self.cursor as usize) < self.source.len() {
            let c = self.source[self.cursor as usize];
            if self.is_line_terminator(c) {
                break;
            }
            self.cursor += 1;
        }
        self.record_comment(CommentKind::Line, start, self.cursor, trailing)?;
        self.module_mode_errors.push(Span::new(start, self.cursor));
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn scan_html_close_comment(&mut self) -> Result<(), LexicalError> {
        debug_assert!(self.allow_html_like_comments);
        debug_assert!(((self.cursor + 2) as usize) < self.source.len());
        debug_assert_eq!(self.source[self.cursor as usize], b'-');
        debug_assert_eq!(self.source[self.cursor as usize + 1], b'-');
        debug_assert_eq!(self.source[self.cursor as usize + 2], b'>');
        let start = self.cursor;
        let trailing = self.can_have_trailing_line_comment();
        self.cursor += 3;
        while (self.cursor as usize) < self.source.len() {
            if self.is_line_terminator(self.source[self.cursor as usize]) {
                break;
            }
            self.cursor += 1;
        }
        self.record_comment(CommentKind::Line, start, self.cursor, trailing)?;
        self.module_mode_errors.push(Span::new(start, self.cursor));
        Ok(())
    }

    #[inline]
    pub fn create_token(&mut self, tag: TokenTag, start: u32, end: u32) -> Token {
        Token::new(start, end, tag, self.consume_token_flags())
    }
}

const SIMPLE_PUNCT_TAG: [TokenTag; 256] = {
    let mut table = [TokenTag::Eof; 256];
    table[b'~' as usize] = TokenTag::BitwiseNot;
    table[b'(' as usize] = TokenTag::LeftParen;
    table[b')' as usize] = TokenTag::RightParen;
    table[b'{' as usize] = TokenTag::LeftBrace;
    table[b'}' as usize] = TokenTag::RightBrace;
    table[b'[' as usize] = TokenTag::LeftBracket;
    table[b']' as usize] = TokenTag::RightBracket;
    table[b';' as usize] = TokenTag::Semicolon;
    table[b',' as usize] = TokenTag::Comma;
    table[b':' as usize] = TokenTag::Colon;
    table[b'@' as usize] = TokenTag::At;
    table
};

/// Tags of the one-byte form of each operator that the fast path accepts,
/// indexed by its byte.
const OPERATOR_TAG: [TokenTag; 256] = {
    let mut table = [TokenTag::Eof; 256];
    table[b'+' as usize] = TokenTag::Plus;
    table[b'-' as usize] = TokenTag::Minus;
    table[b'*' as usize] = TokenTag::Star;
    table[b'%' as usize] = TokenTag::Percent;
    table[b'<' as usize] = TokenTag::LessThan;
    table[b'>' as usize] = TokenTag::GreaterThan;
    table[b'=' as usize] = TokenTag::Assign;
    table[b'!' as usize] = TokenTag::LogicalNot;
    table[b'&' as usize] = TokenTag::BitwiseAnd;
    table[b'|' as usize] = TokenTag::BitwiseOr;
    table[b'^' as usize] = TokenTag::BitwiseXor;
    table[b'?' as usize] = TokenTag::Question;
    table
};

/// Second bytes that can extend an operator instead of ending it, indexed by byte.
/// `!` keeps `<` on the full scanner because of Annex B `<!--` comments.
const OPERATOR_EXTENDS: [bool; 256] = {
    let mut table = [false; 256];
    table[b'+' as usize] = true;
    table[b'-' as usize] = true;
    table[b'*' as usize] = true;
    table[b'.' as usize] = true;
    table[b'<' as usize] = true;
    table[b'>' as usize] = true;
    table[b'=' as usize] = true;
    table[b'!' as usize] = true;
    table[b'&' as usize] = true;
    table[b'|' as usize] = true;
    table[b'?' as usize] = true;
    table
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FastClass {
    Slow,
    Identifier,
    Punctuation,
    Digit,
    Dot,
    Operator,
    Quote,
    Slash,
}

const FAST_CLASS: [FastClass; 256] = {
    let mut table = [FastClass::Slow; 256];
    let mut byte = 0;
    while byte < 256 {
        if (byte >= b'a' as usize && byte <= b'z' as usize)
            || (byte >= b'A' as usize && byte <= b'Z' as usize)
            || byte == b'_' as usize
            || byte == b'$' as usize
        {
            table[byte] = FastClass::Identifier;
        } else if !matches!(SIMPLE_PUNCT_TAG[byte], TokenTag::Eof) {
            table[byte] = FastClass::Punctuation;
        }
        byte += 1;
    }
    let mut digit = b'0' as usize;
    while digit <= b'9' as usize {
        table[digit] = FastClass::Digit;
        digit += 1;
    }
    table[b'.' as usize] = FastClass::Dot;
    table[b'"' as usize] = FastClass::Quote;
    table[b'\'' as usize] = FastClass::Quote;
    table[b'/' as usize] = FastClass::Slash;
    let operators = b"+-*%<>=!&|^?";
    let mut operator = 0;
    while operator < operators.len() {
        table[operators[operator] as usize] = FastClass::Operator;
        operator += 1;
    }
    table
};

/// Returns the position of the line terminator that ends a line comment whose body starts at
/// `pos`, or the source length.
#[inline(never)]
fn line_comment_end(src: &[u8], mut pos: usize) -> usize {
    let lf = u8x16::splat(b'\n');
    let cr = u8x16::splat(b'\r');
    let u2028 = u8x16::splat(0xE2);

    while pos < src.len() {
        while let Some(chunk) = src[pos..].first_chunk::<32>() {
            let b0 = u8x16::from_array(chunk[0..16].try_into().unwrap());
            let b1 = u8x16::from_array(chunk[16..32].try_into().unwrap());
            let m0 = (b0.simd_eq(lf) | b0.simd_eq(cr)) | b0.simd_eq(u2028);
            let m1 = (b1.simd_eq(lf) | b1.simd_eq(cr)) | b1.simd_eq(u2028);
            if (m0 | m1).any() {
                let offset = if m0.any() {
                    m0.first_set().unwrap()
                } else {
                    16 + m1.first_set().unwrap()
                };
                pos += offset;
                if src[pos] != 0xE2 || unicode_separator_len(src, pos) > 0 {
                    return pos;
                }
                pos += 1;
                continue;
            }
            pos += 32;
        }

        while let Some(chunk) = src[pos..].first_chunk::<16>() {
            let bytes = u8x16::from_array(*chunk);
            let matches = (bytes.simd_eq(lf) | bytes.simd_eq(cr)) | bytes.simd_eq(u2028);
            if matches.any() {
                pos += matches.first_set().unwrap();
                if src[pos] != 0xE2 || unicode_separator_len(src, pos) > 0 {
                    return pos;
                }
                pos += 1;
                continue;
            }
            pos += 16;
        }

        while pos < src.len() {
            match src[pos] {
                b'\n' | b'\r' => return pos,
                0xE2 if unicode_separator_len(src, pos) > 0 => return pos,
                _ => pos += 1,
            }
        }
    }
    pos
}

/// Scans a block comment body starting at `pos` when a line terminator has already been seen,
/// returning the position immediately after `*/`, or `None` if unterminated.
#[inline(always)]
fn block_comment_end_after_line_break(src: &[u8], mut pos: usize) -> Option<usize> {
    let star = u8x16::splat(b'*');
    let slash = u8x16::splat(b'/');

    while let Some(chunk) = src.get(pos..).and_then(|rest| rest.first_chunk::<65>()) {
        let m0 = u8x16::from_array(chunk[0..16].try_into().unwrap()).simd_eq(star)
            & u8x16::from_array(chunk[1..17].try_into().unwrap()).simd_eq(slash);
        let m1 = u8x16::from_array(chunk[16..32].try_into().unwrap()).simd_eq(star)
            & u8x16::from_array(chunk[17..33].try_into().unwrap()).simd_eq(slash);
        let m2 = u8x16::from_array(chunk[32..48].try_into().unwrap()).simd_eq(star)
            & u8x16::from_array(chunk[33..49].try_into().unwrap()).simd_eq(slash);
        let m3 = u8x16::from_array(chunk[48..64].try_into().unwrap()).simd_eq(star)
            & u8x16::from_array(chunk[49..65].try_into().unwrap()).simd_eq(slash);
        if ((m0 | m1) | (m2 | m3)).any() {
            if m0.any() {
                return Some(pos + m0.first_set().unwrap() + 2);
            }
            if m1.any() {
                return Some(pos + 16 + m1.first_set().unwrap() + 2);
            }
            if m2.any() {
                return Some(pos + 32 + m2.first_set().unwrap() + 2);
            }
            return Some(pos + 48 + m3.first_set().unwrap() + 2);
        }
        pos += 64;
    }

    while let Some(chunk) = src.get(pos..).and_then(|rest| rest.first_chunk::<17>()) {
        let end = u8x16::from_array(chunk[0..16].try_into().unwrap()).simd_eq(star)
            & u8x16::from_array(chunk[1..17].try_into().unwrap()).simd_eq(slash);
        if end.any() {
            return Some(pos + end.first_set().unwrap() + 2);
        }
        pos += 16;
    }

    while pos + 1 < src.len() {
        if src[pos] == b'*' && src[pos + 1] == b'/' {
            return Some(pos + 2);
        }
        pos += 1;
    }
    None
}

/// Returns the position after the `*/` that ends a block comment whose body starts at `pos`, or
/// `None` when the comment is unterminated. Sets `line_break` when the comment contains a line
/// terminator.
#[inline(never)]
fn block_comment_end(src: &[u8], mut pos: usize, line_break: &mut bool) -> Option<usize> {
    if *line_break {
        return block_comment_end_after_line_break(src, pos);
    }

    let star = u8x16::splat(b'*');
    let slash = u8x16::splat(b'/');
    let lf = u8x16::splat(b'\n');
    let cr = u8x16::splat(b'\r');
    let u2028 = u8x16::splat(0xE2);

    while pos < src.len() {
        while let Some(chunk) = src.get(pos..).and_then(|rest| rest.first_chunk::<17>()) {
            let bytes = u8x16::from_array(chunk[0..16].try_into().unwrap());
            let next = u8x16::from_array(chunk[1..17].try_into().unwrap());
            let end = bytes.simd_eq(star) & next.simd_eq(slash);
            let special = (end | bytes.simd_eq(lf)) | (bytes.simd_eq(cr) | bytes.simd_eq(u2028));
            if special.any() {
                let offset = special.first_set().unwrap();
                let hit = pos + offset;
                match chunk[offset] {
                    b'*' => return Some(hit + 2),
                    b'\n' | b'\r' => {
                        *line_break = true;
                        return block_comment_end_after_line_break(src, hit + 1);
                    }
                    _ => {
                        let lt_len = unicode_separator_len(src, hit) as usize;
                        if lt_len > 0 {
                            *line_break = true;
                            return block_comment_end_after_line_break(src, hit + lt_len);
                        }
                        pos = hit + 1;
                        continue;
                    }
                }
            }
            pos += 16;
        }

        match src[pos] {
            b'*' if pos + 1 < src.len() && src[pos + 1] == b'/' => return Some(pos + 2),
            b'\n' | b'\r' => {
                *line_break = true;
                return block_comment_end_after_line_break(src, pos + 1);
            }
            0xE2 => {
                let lt_len = unicode_separator_len(src, pos) as usize;
                if lt_len > 0 {
                    *line_break = true;
                    return block_comment_end_after_line_break(src, pos + lt_len);
                }
                pos += 1;
            }
            _ => pos += 1,
        }
    }
    None
}

/// Returns the token flags of a fast-path token, which may only follow a line break.
#[inline]
fn fast_token_flags(line_break: bool) -> u8 {
    if line_break {
        flag_mask(TokenFlag::LineTerminatorBefore)
    } else {
        0
    }
}

#[inline]
fn is_surrogate_codepoint(cp: u32) -> bool {
    (0xD800..=0xDFFF).contains(&cp)
}

#[inline]
fn is_utf16_high_surrogate(cp: u32) -> bool {
    (0xD800..=0xDBFF).contains(&cp)
}

fn get_escaped_keyword_type(lexeme: &[u8]) -> TokenTag {
    debug_assert!(!lexeme.is_empty());
    let mut buf = [0u8; 11];
    let mut out = 0usize;
    let mut i = 0usize;

    while i < lexeme.len() {
        if out == buf.len() {
            return TokenTag::Identifier;
        }
        if lexeme[i] == b'\\' && i + 1 < lexeme.len() && lexeme[i + 1] == b'u' {
            let Some(parsed) = parse_unicode_escape(lexeme, i + 2) else {
                return TokenTag::Identifier;
            };
            if parsed.value.to_u32() >= 0x80 {
                return TokenTag::Identifier;
            }
            buf[out] = parsed.value.to_u32() as u8;
            out += 1;
            i = parsed.end;
        } else {
            if !lexeme[i].is_ascii() {
                return TokenTag::Identifier;
            }
            buf[out] = lexeme[i];
            out += 1;
            i += 1;
        }
    }

    get_keyword_type(&buf[..out])
}

pub fn lexical_error_message(error_type: LexicalError) -> &'static str {
    match error_type {
        LexicalError::InvalidHexEscape => "Invalid hexadecimal escape sequence",
        LexicalError::UnterminatedString => "Unterminated string literal",
        LexicalError::NonTerminatedTemplateLiteral => "Unterminated template literal",
        LexicalError::UnterminatedRegexLiteral => "Unterminated regular expression literal",
        LexicalError::InvalidRegexLineTerminator => {
            "Line terminator not allowed in regular expression literal"
        }
        LexicalError::InvalidIdentifierStart => "Invalid character at start of identifier",
        LexicalError::InvalidIdentifierContinue => "Invalid character in identifier",
        LexicalError::UnterminatedMultiLineComment => "Unterminated multi-line comment",
        LexicalError::InvalidUnicodeEscape => "Invalid Unicode escape sequence",
        LexicalError::InvalidOctalEscape => "Invalid octal escape sequence",
        LexicalError::InvalidOctalLiteralDigit => {
            "Octal literal must contain at least one octal digit"
        }
        LexicalError::InvalidBinaryLiteral => {
            "Binary literal must contain at least one binary digit"
        }
        LexicalError::InvalidHexLiteral => {
            "Hexadecimal literal must contain at least one hex digit"
        }
        LexicalError::InvalidExponentPart => "Exponent part is missing a number",
        LexicalError::NumericSeparatorMisuse => "Numeric separators must appear between digits",
        LexicalError::ConsecutiveNumericSeparators => {
            "Numeric literal cannot contain consecutive separators"
        }
        LexicalError::InvalidBigIntSuffix => {
            "BigInt literal cannot contain decimal point or exponent"
        }
        LexicalError::IdentifierAfterNumericLiteral => {
            "Identifier cannot immediately follow a numeric literal"
        }
        LexicalError::InvalidUtf8 => "Invalid UTF-8 byte sequence",
        LexicalError::JsxIdentifierCannotContainEscapes => {
            "JSX tag names cannot contain escape sequences"
        }
        LexicalError::JsxIdentifierCannotStartWithBackslash => {
            "JSX tag names cannot start with a backslash"
        }
    }
}

pub fn lexical_error_help(error_type: LexicalError) -> &'static str {
    match error_type {
        LexicalError::InvalidHexEscape => {
            "Try adding two hexadecimal digits here (e.g., \\x41 for 'A')"
        }
        LexicalError::UnterminatedString => {
            "Try adding a closing quote here to complete the string"
        }
        LexicalError::NonTerminatedTemplateLiteral => {
            "Try adding a closing backtick (`) here to complete the template"
        }
        LexicalError::UnterminatedRegexLiteral => {
            "Try adding a closing slash (/) here, optionally followed by flags (g, i, m, etc.)"
        }
        LexicalError::InvalidRegexLineTerminator => {
            "Try removing the line break here or escaping it within the regex pattern"
        }
        LexicalError::InvalidIdentifierStart => {
            "Try starting the identifier here with a letter (a-z, A-Z), underscore (_), or dollar sign ($)"
        }
        LexicalError::InvalidIdentifierContinue => {
            "Try using a valid identifier character here (letters, digits, underscore, or dollar sign)"
        }
        LexicalError::UnterminatedMultiLineComment => {
            "Try adding the closing delimiter (*/) here to complete the comment"
        }
        LexicalError::InvalidUnicodeEscape => {
            "Try using \\uHHHH (4 hex digits) or \\u{HHHHHH} (1-6 hex digits) here"
        }
        LexicalError::InvalidOctalEscape => {
            "Try using a valid octal sequence here (\\0-7, \\00-77, or \\000-377)"
        }
        LexicalError::InvalidOctalLiteralDigit => {
            "Try adding at least one octal digit (0-7) here after '0o'"
        }
        LexicalError::InvalidBinaryLiteral => {
            "Try adding at least one binary digit (0 or 1) here after '0b'"
        }
        LexicalError::InvalidHexLiteral => {
            "Try adding at least one hex digit (0-9, a-f, A-F) here after '0x'"
        }
        LexicalError::InvalidExponentPart => {
            "Try adding digits here after the exponent (e.g., e10, e-5, E+2)"
        }
        LexicalError::NumericSeparatorMisuse => {
            "Remove the separator or place it between two digits"
        }
        LexicalError::ConsecutiveNumericSeparators => {
            "Try removing one of the consecutive underscores here"
        }
        LexicalError::InvalidBigIntSuffix => {
            "Try removing the 'n' suffix here, or remove the decimal point/exponent from the number"
        }
        LexicalError::IdentifierAfterNumericLiteral => {
            "Try adding whitespace here between the number and identifier"
        }
        LexicalError::InvalidUtf8 => {
            "The source file contains invalid UTF-8 encoding. Ensure the file is saved with valid UTF-8 encoding"
        }
        LexicalError::JsxIdentifierCannotContainEscapes => {
            "Remove the escape sequence and use the literal character instead"
        }
        LexicalError::JsxIdentifierCannotStartWithBackslash => {
            "JSX tag names must be plain identifiers without escape sequences"
        }
    }
}

/// Keywords and contextual keywords with their token tags.
const KEYWORDS: [(&[u8], TokenTag); 85] = [
    (b"if", TokenTag::If),
    (b"of", TokenTag::Of),
    (b"in", TokenTag::In),
    (b"do", TokenTag::Do),
    (b"as", TokenTag::As),
    (b"is", TokenTag::Is),
    (b"any", TokenTag::Any),
    (b"for", TokenTag::For),
    (b"get", TokenTag::Get),
    (b"let", TokenTag::Let),
    (b"new", TokenTag::New),
    (b"out", TokenTag::Out),
    (b"set", TokenTag::Set),
    (b"try", TokenTag::Try),
    (b"var", TokenTag::Var),
    (b"case", TokenTag::Case),
    (b"this", TokenTag::This),
    (b"else", TokenTag::Else),
    (b"enum", TokenTag::Enum),
    (b"void", TokenTag::Void),
    (b"with", TokenTag::With),
    (b"null", TokenTag::NullLiteral),
    (b"type", TokenTag::Type),
    (b"true", TokenTag::True),
    (b"from", TokenTag::From),
    (b"await", TokenTag::Await),
    (b"async", TokenTag::Async),
    (b"break", TokenTag::Break),
    (b"const", TokenTag::Const),
    (b"class", TokenTag::Class),
    (b"catch", TokenTag::Catch),
    (b"defer", TokenTag::Defer),
    (b"false", TokenTag::False),
    (b"infer", TokenTag::Infer),
    (b"keyof", TokenTag::Keyof),
    (b"never", TokenTag::Never),
    (b"super", TokenTag::Super),
    (b"throw", TokenTag::Throw),
    (b"using", TokenTag::Using),
    (b"while", TokenTag::While),
    (b"yield", TokenTag::Yield),
    (b"assert", TokenTag::Assert),
    (b"bigint", TokenTag::Bigint),
    (b"delete", TokenTag::Delete),
    (b"export", TokenTag::Export),
    (b"global", TokenTag::Global),
    (b"import", TokenTag::Import),
    (b"module", TokenTag::Module),
    (b"number", TokenTag::Number),
    (b"object", TokenTag::Object),
    (b"public", TokenTag::Public),
    (b"return", TokenTag::Return),
    (b"source", TokenTag::Source),
    (b"static", TokenTag::Static),
    (b"string", TokenTag::String),
    (b"switch", TokenTag::Switch),
    (b"symbol", TokenTag::Symbol),
    (b"typeof", TokenTag::Typeof),
    (b"unique", TokenTag::Unique),
    (b"boolean", TokenTag::Boolean),
    (b"declare", TokenTag::Declare),
    (b"default", TokenTag::Default),
    (b"extends", TokenTag::Extends),
    (b"finally", TokenTag::Finally),
    (b"package", TokenTag::Package),
    (b"private", TokenTag::Private),
    (b"require", TokenTag::Require),
    (b"unknown", TokenTag::Unknown),
    (b"abstract", TokenTag::Abstract),
    (b"continue", TokenTag::Continue),
    (b"debugger", TokenTag::Debugger),
    (b"function", TokenTag::Function),
    (b"readonly", TokenTag::Readonly),
    (b"satisfies", TokenTag::Satisfies),
    (b"undefined", TokenTag::Undefined),
    (b"accessor", TokenTag::Accessor),
    (b"interface", TokenTag::Interface),
    (b"namespace", TokenTag::Namespace),
    (b"protected", TokenTag::Protected),
    (b"asserts", TokenTag::Asserts),
    (b"intrinsic", TokenTag::Intrinsic),
    (b"override", TokenTag::Override),
    (b"constructor", TokenTag::Constructor),
    (b"implements", TokenTag::Implements),
    (b"instanceof", TokenTag::Instanceof),
];

/// The length of the longest entry in [`KEYWORDS`].
const MAX_KEYWORD_LEN: usize = 11;

/// The multiplier of the keyword hash. It maps every entry in [`KEYWORDS`] to a
/// different slot; [`build_keyword_table`] rejects a collision at compile time.
const KEYWORD_HASH_MULTIPLIER: u64 = 0xf52b_5853_3d7a_32d9;

/// A keyword hash table slot. `lo` holds bytes 0..8 and `hi` holds bytes 8..
/// of the zero-padded keyword in little-endian order. Empty slots hold zero
/// words, which no identifier matches.
#[derive(Clone, Copy)]
#[repr(align(16))]
struct KeywordSlot {
    lo: u64,
    hi: u32,
    tag: TokenTag,
}

static KEYWORD_TABLE: [KeywordSlot; 256] = build_keyword_table();

#[inline]
const fn keyword_hash(lo: u64, hi: u32) -> usize {
    (lo.wrapping_add(hi as u64)
        .wrapping_mul(KEYWORD_HASH_MULTIPLIER)
        >> 56) as usize
}

const fn build_keyword_table() -> [KeywordSlot; 256] {
    let mut table = [KeywordSlot {
        lo: 0,
        hi: 0,
        tag: TokenTag::Identifier,
    }; 256];
    let mut i = 0;
    while i < KEYWORDS.len() {
        let (keyword, tag) = KEYWORDS[i];
        assert!(keyword.len() >= 2 && keyword.len() <= MAX_KEYWORD_LEN);
        let mut bytes = [0u8; 16];
        let mut j = 0;
        while j < keyword.len() {
            bytes[j] = keyword[j];
            j += 1;
        }
        let lo = u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]);
        let hi = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let slot = keyword_hash(lo, hi);
        assert!(table[slot].lo == 0, "keyword hash collision");
        table[slot] = KeywordSlot { lo, hi, tag };
        i += 1;
    }
    table
}

// INLINE: This is a very hot path. Reuse identifier bytes
// already loaded by the caller and avoid preserving
// token state across a separate keyword-lookup call.
#[inline]
fn get_keyword_type(lexeme: &[u8]) -> TokenTag {
    let len = lexeme.len();
    // Pack the lexeme into zero-padded little-endian words. Two overlapping
    // loads cover every length in a class; their shared bytes are equal, so
    // OR-ing the shifted end load onto the start load is exact.
    let (lo, hi) = match len {
        2..=3 => {
            let start = u64::from(u16::from_le_bytes([lexeme[0], lexeme[1]]));
            let end = u64::from(u16::from_le_bytes([lexeme[len - 2], lexeme[len - 1]]));
            (start | (end << (8 * (len - 2))), 0)
        }
        4..=7 => {
            let start = u64::from(u32::from_le_bytes(lexeme[..4].try_into().unwrap()));
            let end = u64::from(u32::from_le_bytes(lexeme[len - 4..].try_into().unwrap()));
            (start | (end << (8 * (len - 4))), 0)
        }
        8..=MAX_KEYWORD_LEN => {
            let start = u64::from_le_bytes(lexeme[..8].try_into().unwrap());
            let end = u64::from_le_bytes(lexeme[len - 8..].try_into().unwrap());
            // Keep bytes 8..len, which are the top `len - 8` bytes of `end`.
            (start, ((end >> (8 * (15 - len))) >> 8) as u32)
        }
        _ => return TokenTag::Identifier,
    };
    keyword_type_of_words(lo, hi)
}

/// Looks up a lexeme packed as in [`KeywordSlot`]: `lo` holds bytes 0..8 and `hi` holds bytes
/// 8..12, both zero-padded.
#[inline]
fn keyword_type_of_words(lo: u64, hi: u32) -> TokenTag {
    let slot = &KEYWORD_TABLE[keyword_hash(lo, hi)];
    if slot.lo == lo && slot.hi == hi {
        slot.tag
    } else {
        TokenTag::Identifier
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next_template(source: &str) -> Result<Token, LexicalError> {
        let allocator = Allocator::new();
        let mut lexer = Lexer::init(
            &allocator,
            source,
            false,
            CommentMode::None,
            NoTokenParserConfig,
        );
        let mut token = Token::eof(0);
        lexer.next_token(&mut token)?;
        Ok(token)
    }

    fn next_after_trivia(source: &str, allow_html_like_comments: bool) -> Token {
        let allocator = Allocator::new();
        let mut lexer = Lexer::init(
            &allocator,
            source,
            allow_html_like_comments,
            CommentMode::None,
            NoTokenParserConfig,
        );
        let mut token = Token::eof(0);
        lexer.next_token(&mut token).unwrap();
        token
    }

    #[test]
    fn initialization() {
        let allocator = Allocator::new();
        let small_source = " ".repeat(512);

        let small = Lexer::init(
            &allocator,
            &small_source,
            false,
            CommentMode::Flat,
            NoTokenParserConfig,
        );
        assert_eq!(small.comments.capacity(), 0);

        let large_source = " ".repeat(2 * 1024 * 1024);
        let collecting = Lexer::init(
            &allocator,
            &large_source,
            false,
            CommentMode::Flat,
            NoTokenParserConfig,
        );
        assert_eq!(collecting.comments.capacity(), large_source.len() / 256);

        let ignoring = Lexer::init(
            &allocator,
            &large_source,
            false,
            CommentMode::None,
            NoTokenParserConfig,
        );
        assert_eq!(ignoring.comments.capacity(), 0);
    }

    fn listed_keyword_type(lexeme: &[u8]) -> TokenTag {
        KEYWORDS
            .iter()
            .find(|(keyword, _)| *keyword == lexeme)
            .map_or(TokenTag::Identifier, |&(_, tag)| tag)
    }

    /// The fast identifier scan's tag with readable padding and at EOF.
    fn scanned_keyword_types(lexeme: &[u8]) -> [TokenTag; 2] {
        let padded = [lexeme, b" ".repeat(16).as_slice()].concat();
        [padded.as_slice(), lexeme].map(|bytes| {
            let allocator = Allocator::new();
            let source = str::from_utf8(bytes).unwrap();
            let mut lexer = Lexer::init(
                &allocator,
                source,
                false,
                CommentMode::None,
                NoTokenParserConfig,
            );
            let mut token = Token::eof(0);
            assert!(lexer.scan_ascii_identifier(0, 0, &mut token));
            assert_eq!(token.end() as usize, lexeme.len());
            token.tag()
        })
    }

    #[test]
    fn keywords() {
        for (keyword, tag) in KEYWORDS {
            assert_eq!(get_keyword_type(keyword), tag);
            assert_eq!(scanned_keyword_types(keyword), [tag; 2]);

            let mut variants = vec![
                keyword[..keyword.len() - 1].to_vec(),
                [keyword, b"x"].concat(),
            ];
            for i in 0..keyword.len() {
                let mut changed = keyword.to_vec();
                changed[i] = b'_';
                variants.push(changed);
            }
            for variant in variants {
                assert_eq!(get_keyword_type(&variant), listed_keyword_type(&variant));
                assert_eq!(
                    scanned_keyword_types(&variant),
                    [listed_keyword_type(&variant); 2]
                );
            }
        }

        assert_eq!(get_keyword_type(b"a"), TokenTag::Identifier);

        assert_eq!(get_keyword_type(b"constructors"), TokenTag::Identifier);

        // Lexemes around the SIMD batch and block boundaries.
        for len in [1, 12, 15, 16, 17, 40, 63, 64, 65] {
            let lexeme = b"constructor".repeat(6)[..len].to_vec();
            assert_eq!(scanned_keyword_types(&lexeme), [TokenTag::Identifier; 2]);
        }
    }

    #[test]
    fn trivia() {
        let token = next_after_trivia(" \t\x0B\x0Cname", false);
        assert_eq!(token.span(), Span::new(4, 8));
        assert!(!token.has_line_terminator_before());

        let token = next_after_trivia("\r\nname", false);
        assert_eq!(token.span(), Span::new(2, 6));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("// line\nname", false);
        assert_eq!(token.span(), Span::new(8, 12));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("/* block\ncomment */name", false);
        assert_eq!(token.span(), Span::new(19, 23));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("\u{2028}name", false);
        assert_eq!(token.span(), Span::new(3, 7));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("\u{00A0}name", false);
        assert_eq!(token.span(), Span::new(2, 6));
        assert!(!token.has_line_terminator_before());

        assert!(next_template("\u{0085}name").is_err());

        let token = next_after_trivia("//\u{0085}name", false);
        assert_eq!(token.tag(), TokenTag::Eof);

        let token = next_after_trivia("<!-- comment\nname", true);
        assert_eq!(token.span(), Span::new(13, 17));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("<!-- --> \"\nname", true);
        assert_eq!(token.span(), Span::new(11, 15));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("<!-- --> \"\r\nname", true);
        assert_eq!(token.span(), Span::new(12, 16));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("<!-- --> \"\u{2028}name", true);
        assert_eq!(token.span(), Span::new(13, 17));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("<!-- --> \"\u{2029}name", true);
        assert_eq!(token.span(), Span::new(13, 17));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia("<!-- --> \"", true);
        assert_eq!(token.tag(), TokenTag::Eof);
        assert_eq!(token.span(), Span::new(10, 10));

        let token = next_after_trivia("--> comment\nname", true);
        assert_eq!(token.span(), Span::new(12, 16));
        assert!(token.has_line_terminator_before());

        let token = next_after_trivia(" \t--> comment\nname", true);
        assert_eq!(token.span(), Span::new(14, 18));
        assert!(token.has_line_terminator_before());

        assert_eq!(
            next_template("/*/"),
            Err(LexicalError::UnterminatedMultiLineComment)
        );

        let token = next_after_trivia("/*/*/name", false);
        assert_eq!(token.span(), Span::new(5, 9));
        assert!(!token.has_line_terminator_before());

        let token = next_after_trivia("/**/name", false);
        assert_eq!(token.span(), Span::new(4, 8));
        assert!(!token.has_line_terminator_before());

        let token = next_after_trivia("/* \u{2014} */name", false);
        assert_eq!(token.span(), Span::new(9, 13));
        assert!(!token.has_line_terminator_before());

        let token = next_after_trivia("/* \u{2028} */name", false);
        assert_eq!(token.span(), Span::new(9, 13));
        assert!(token.has_line_terminator_before());

        // Block and line comment endings around SIMD batch boundaries.
        for len in [15, 16, 17, 31, 32, 33, 63, 64, 65] {
            let body = "a".repeat(len);
            let single = format!("/*{body}*/name");
            let token = next_after_trivia(&single, false);
            assert_eq!(token.span(), Span::new(len as u32 + 4, len as u32 + 8));
            assert!(!token.has_line_terminator_before());

            let multi = format!("\n/*{body}*/name");
            let token = next_after_trivia(&multi, false);
            assert_eq!(token.span(), Span::new(len as u32 + 5, len as u32 + 9));
            assert!(token.has_line_terminator_before());

            let line = format!("//{body}\u{2014}x\nname");
            let token = next_after_trivia(&line, false);
            assert_eq!(token.span(), Span::new(len as u32 + 7, len as u32 + 11));
            assert!(token.has_line_terminator_before());
        }
    }

    #[test]
    fn template() {
        let token = next_template("`plain $ value`").unwrap();
        assert_eq!(token.tag(), TokenTag::NoSubstitutionTemplate);
        assert_eq!(token.span(), Span::new(0, 15));

        let token = next_template("`head ${value}`").unwrap();
        assert_eq!(token.tag(), TokenTag::TemplateHead);
        assert_eq!(token.span(), Span::new(0, 8));

        let token = next_template("`escaped \\` value`").unwrap();
        assert_eq!(token.tag(), TokenTag::NoSubstitutionTemplate);
        assert!(token.is_escaped());

        let token = next_template("`first\r\nsecond`").unwrap();
        assert_eq!(token.tag(), TokenTag::NoSubstitutionTemplate);
        assert!(token.is_escaped());

        let allocator = Allocator::new();

        let mut lexer = Lexer::init(
            &allocator,
            "}middle ${value}",
            false,
            CommentMode::None,
            NoTokenParserConfig,
        );
        let token = lexer.re_scan_template_continuation(0).unwrap();
        assert_eq!(token.tag(), TokenTag::TemplateMiddle);
        assert_eq!(token.span(), Span::new(0, 10));

        let mut lexer = Lexer::init(
            &allocator,
            "}tail`",
            false,
            CommentMode::None,
            NoTokenParserConfig,
        );
        let token = lexer.re_scan_template_continuation(0).unwrap();
        assert_eq!(token.tag(), TokenTag::TemplateTail);
        assert_eq!(token.span(), Span::new(0, 6));

        assert_eq!(
            next_template("`unterminated"),
            Err(LexicalError::NonTerminatedTemplateLiteral)
        );
    }
}
