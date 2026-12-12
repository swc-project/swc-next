//! Direct pull-lexer with 32-byte dual-lane SSSE3 identifier scanning
//! and context-specialized fast paths (`advance_property_name_into`,
//! `try_consume_dot_prop`, `peek_ascii_byte`).

pub(crate) mod ident;
pub(crate) mod string;

pub use string::{decode_identifier_escapes, decode_string_escapes};

use memchr::{memchr, memchr2, memchr3};
use swc_next_allocator::{Allocator, vec::ArenaVec};
use swc_next_ecma_ast::{Comment, CommentKind, CommentPosition, Span};
use swc_next_simd::memchr::memchr4;

use crate::{
    config::{CommentMode, NoTokenParserConfig, ParserConfig},
    token::{Token, TokenFlags, TokenKind},
    unicode::{can_continue_id, can_start_id},
};

#[cfg(not(all(
    target_arch = "x86_64",
    target_feature = "avx2",
    target_feature = "bmi1",
    target_feature = "bmi2"
)))]
use ident::ident_stop_mask_16;
use ident::{
    IDENT_CLASS, classify_ident_or_keyword, is_ident_continue_ascii, lookup_keyword_slice,
    needs_slow_ident_scan, scan_ident_end_fast,
};
#[cfg(target_arch = "x86_64")]
use ident::{
    classify_ident_or_keyword_len32_bmi2, ident_stop_mask_32_avx2, scan_ident_end_avx2,
    verify_ts_long_keyword_tail,
};
use string::{
    code_point_at, is_multi_byte_space, parse_hex2, parse_octal, parse_unicode_escape,
    unicode_separator_len,
};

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

impl LexicalError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::UnterminatedString => "Unterminated string literal",
            Self::NonTerminatedTemplateLiteral => "Unterminated template literal",
            Self::UnterminatedRegexLiteral => "Unterminated regular expression literal",
            Self::InvalidRegexLineTerminator => "Line terminator in regular expression literal",
            Self::InvalidIdentifierStart => "Invalid identifier start character",
            Self::InvalidIdentifierContinue => "Invalid identifier continuation character",
            Self::UnterminatedMultiLineComment => "Unterminated multi-line comment",
            Self::InvalidUnicodeEscape => "Invalid unicode escape sequence",
            Self::InvalidHexEscape => "Invalid hexadecimal escape sequence",
            Self::InvalidOctalEscape => "Invalid octal escape sequence",
            Self::InvalidOctalLiteralDigit => "Invalid digit in octal literal",
            Self::InvalidBinaryLiteral => "Invalid binary literal",
            Self::InvalidHexLiteral => "Invalid hexadecimal literal",
            Self::InvalidExponentPart => "Invalid exponent in numeric literal",
            Self::NumericSeparatorMisuse => "Numeric separator cannot be used here",
            Self::ConsecutiveNumericSeparators => "Numeric separators cannot be consecutive",
            Self::InvalidBigIntSuffix => "Invalid BigInt literal",
            Self::IdentifierAfterNumericLiteral => {
                "Identifier directly after numeric literal is not allowed"
            }
            Self::InvalidUtf8 => "Invalid UTF-8 sequence",
            Self::JsxIdentifierCannotContainEscapes => {
                "JSX identifier cannot contain escape sequences"
            }
            Self::JsxIdentifierCannotStartWithBackslash => {
                "JSX identifier cannot start with a backslash"
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hashbang {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegexParts {
    pub span: Span,
    pub pattern: Span,
    pub flags: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LexerCheckpoint {
    pub cursor: u32,
    pub prev_kind: TokenKind,
    pub prev_end: u32,
    pub comments_len: usize,
    pub pending_comment_start: usize,
    pub tokens_len: usize,
    pub module_errors_len: usize,
    pub errors_len: usize,
}

/// Unified single-lookup 256-byte fast-classification table (4 cache lines total):
/// - `0` (`TokenKind::Eof`): non-trivial (operators, digits, strings, trivia, comments, slow)
/// - `TokenKind::Ident as u8`: ASCII identifier start (`a-z`, `A-Z`, `_`, `$`)
/// - `1..TokenKind::Ident as u8`: exact 1-byte simple punctuator `TokenKind`!
///
/// Replaces separate `HOT_CLASS` + `SIMPLE_PUNCT` lookups with ONE load.
#[repr(align(64))]
pub(crate) struct FastKindTable(pub(crate) [u8; 256]);

pub(crate) static FAST_KIND: FastKindTable = {
    let mut t = [0u8; 256];
    t[b'(' as usize] = TokenKind::LParen as u8;
    t[b')' as usize] = TokenKind::RParen as u8;
    t[b'{' as usize] = TokenKind::LBrace as u8;
    t[b'}' as usize] = TokenKind::RBrace as u8;
    t[b'[' as usize] = TokenKind::LBracket as u8;
    t[b']' as usize] = TokenKind::RBracket as u8;
    t[b';' as usize] = TokenKind::Semi as u8;
    t[b',' as usize] = TokenKind::Comma as u8;
    t[b':' as usize] = TokenKind::Colon as u8;
    t[b'~' as usize] = TokenKind::Tilde as u8;
    t[b'@' as usize] = TokenKind::At as u8;
    let mut b = b'a' as usize;
    while b <= b'z' as usize {
        t[b] = TokenKind::Ident as u8;
        b += 1;
    }
    b = b'A' as usize;
    while b <= b'Z' as usize {
        t[b] = TokenKind::Ident as u8;
        b += 1;
    }
    t[b'_' as usize] = TokenKind::Ident as u8;
    t[b'$' as usize] = TokenKind::Ident as u8;
    FastKindTable(t)
};

/// Hot-field-first `#[repr(C)]` layout so all hot lexer fields stay in Cache Line 0.
#[repr(C)]
pub struct Lexer<'a, C: ParserConfig = NoTokenParserConfig, const IS_TS: bool = false> {
    // --- Cache Line 0 (touched on EVERY token!) ---
    pub(crate) source: &'a [u8], // 0x00 (16B)
    pub(crate) safe_end: usize,  // 0x10 (8B) source.len().saturating_sub(33)
    pub(crate) cursor: u32,      // 0x18 (4B)
    pub(crate) prev_end: u32,    // 0x1C (4B)
    #[cfg(all(
        target_arch = "x86_64",
        not(all(
            target_feature = "avx2",
            target_feature = "bmi1",
            target_feature = "bmi2"
        ))
    ))]
    advance_fn: unsafe fn(&mut Self, &mut Token) -> TokenKind, // 0x20 (8B) monomorphic fast dispatch!
    pub(crate) prev_kind: TokenKind,
    #[cfg(target_arch = "x86_64")]
    has_avx2_bmi2: bool,
    pub(crate) allow_html_comments: bool,
    pub(crate) comment_mode: CommentMode,
    pub(crate) decode_jsx_html_entities: bool,
    pub(crate) hashbang: Option<Hashbang>,
    pub(crate) comments: ArenaVec<'a, Comment>,
    pub(crate) tokens: ArenaVec<'a, Token>,
    pub(crate) module_mode_errors: ArenaVec<'a, Span>,
    pending_comment_start: usize,
    /// Lexical errors accumulated during scanning; drained once at parse end.
    pub(crate) errors: Vec<(LexicalError, u32)>,
    pub(crate) last_error: Option<(LexicalError, u32)>,
    _config: C,
}

impl<'a, C: ParserConfig, const IS_TS: bool> Lexer<'a, C, IS_TS> {
    pub fn new(
        allocator: &'a Allocator,
        source: &'a str,
        allow_html_comments: bool,
        comment_mode: CommentMode,
        decode_jsx_html_entities: bool,
        config: C,
    ) -> Self {
        debug_assert!(u32::try_from(source.len()).is_ok());
        let comment_cap = if comment_mode == CommentMode::Flat && source.len() >= 2 * 1024 * 1024 {
            source.len() / 256
        } else {
            0
        };
        let token_cap = if C::COLLECT_TOKENS {
            (source.len() / 3).max(64)
        } else {
            0
        };
        #[cfg(target_arch = "x86_64")]
        let has_avx2_bmi2 = std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("bmi1")
            && std::arch::is_x86_feature_detected!("bmi2");
        let bytes = source.as_bytes();
        let mut lexer = Self {
            source: bytes,
            safe_end: bytes.len().saturating_sub(33),
            cursor: 0,
            prev_end: 0,
            #[cfg(all(
                target_arch = "x86_64",
                not(all(
                    target_feature = "avx2",
                    target_feature = "bmi1",
                    target_feature = "bmi2"
                ))
            ))]
            advance_fn: if has_avx2_bmi2 {
                Self::advance_into_avx2
            } else {
                Self::advance_into_fallback_trampoline
            },
            prev_kind: TokenKind::Eof,
            #[cfg(target_arch = "x86_64")]
            has_avx2_bmi2,
            allow_html_comments,
            comment_mode,
            decode_jsx_html_entities,
            hashbang: None,
            comments: ArenaVec::with_capacity_in(comment_cap, allocator),
            tokens: ArenaVec::with_capacity_in(token_cap, allocator),
            module_mode_errors: ArenaVec::new_in(allocator),
            pending_comment_start: 0,
            errors: Vec::new(),
            last_error: None,
            _config: config,
        };
        lexer.skip_hashbang();
        lexer
    }

    fn skip_hashbang(&mut self) {
        if self.source.len() >= 2 && self.source[0] == b'#' && self.source[1] == b'!' {
            let mut end = 2usize;
            while end < self.source.len() {
                let b = self.source[end];
                if b == b'\n'
                    || b == b'\r'
                    || (b == 0xE2 && unicode_separator_len(self.source, end) > 0)
                {
                    break;
                }
                end += 1;
            }
            self.hashbang = Some(Hashbang {
                start: 2,
                len: (end - 2) as u32,
            });
            self.cursor = end as u32;
            self.prev_end = end as u32;
        }
    }

    #[inline(always)]
    pub fn cursor(&self) -> u32 {
        self.cursor
    }

    #[inline(always)]
    pub fn has_avx2_bmi2(&self) -> bool {
        #[cfg(all(
            target_arch = "x86_64",
            target_feature = "avx2",
            target_feature = "bmi1",
            target_feature = "bmi2"
        ))]
        {
            true
        }
        #[cfg(all(
            target_arch = "x86_64",
            not(all(
                target_feature = "avx2",
                target_feature = "bmi1",
                target_feature = "bmi2"
            ))
        ))]
        {
            self.has_avx2_bmi2
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            false
        }
    }

    #[inline(always)]
    pub fn checkpoint(&self) -> LexerCheckpoint {
        LexerCheckpoint {
            cursor: self.cursor,
            prev_kind: self.prev_kind,
            prev_end: self.prev_end,
            comments_len: self.comments.len(),
            pending_comment_start: self.pending_comment_start,
            tokens_len: self.tokens.len(),
            module_errors_len: self.module_mode_errors.len(),
            errors_len: self.errors.len(),
        }
    }

    #[inline]
    pub fn restore(&mut self, cp: LexerCheckpoint) {
        self.cursor = cp.cursor;
        self.prev_kind = cp.prev_kind;
        self.prev_end = cp.prev_end;
        self.comments.truncate(cp.comments_len);
        self.pending_comment_start = cp.pending_comment_start;
        if C::COLLECT_TOKENS {
            self.tokens.truncate(cp.tokens_len);
        }
        self.module_mode_errors.truncate(cp.module_errors_len);
        self.errors.truncate(cp.errors_len);
        self.last_error = None;
    }

    #[inline]
    pub fn rewind_to(&mut self, cursor: u32, prev_kind: TokenKind, prev_end: u32) {
        self.cursor = cursor;
        self.prev_kind = prev_kind;
        self.prev_end = prev_end;
        self.last_error = None;
        while let Some(last) = self.comments.last() {
            if last.span.start >= cursor {
                self.comments.pop();
            } else {
                break;
            }
        }
        if self.pending_comment_start > self.comments.len() {
            self.pending_comment_start = self.comments.len();
        }
        while let Some(last) = self.module_mode_errors.last() {
            if last.start >= cursor {
                self.module_mode_errors.pop();
            } else {
                break;
            }
        }
    }

    #[inline(always)]
    fn push_token(&mut self, tok: Token) -> Token {
        if C::COLLECT_TOKENS {
            self.tokens.push(tok);
        }
        tok
    }

    #[inline(always)]
    pub fn replace_last_collected_token(&mut self, tok: Token) {
        if C::COLLECT_TOKENS
            && let Some(last) = self.tokens.last_mut()
        {
            *last = tok;
        }
    }

    /// Ultra-fast 3-instruction zero-checkpoint lookahead for single-byte checks
    /// like `:` (label), `=` (arrow/assign), `{` (static block), `(` (method/call).
    /// Returns `(byte, had_line_break)` when the next token starts cleanly with an
    /// ASCII non-slash byte, or `None` if a comment/EOF/non-ASCII needs full lexing.
    #[inline(always)]
    pub fn peek_ascii_byte(&self) -> Option<(u8, bool)> {
        let src = self.source;
        let len = src.len();
        let mut pos = self.cursor as usize;
        if pos >= len {
            return None;
        }
        let mut b = unsafe { *src.as_ptr().add(pos) };
        let mut lb = false;
        if b == b' ' {
            pos += 1;
            if pos >= len {
                return None;
            }
            b = unsafe { *src.as_ptr().add(pos) };
        } else if b == b'\n' {
            lb = true;
            pos = skip_lf_indent(src, pos + 1);
            if pos >= len {
                return None;
            }
            b = unsafe { *src.as_ptr().add(pos) };
        }
        if b > b' ' && b != b'/' && b < 0x80 {
            Some((b, lb))
        } else {
            None
        }
    }

    // =========================================================================
    // Direct Leaf Pull-Lexer (Zero-Push Fast Path + Dual-Lane SSSE3 Idents)
    // =========================================================================

    /// Unified ~300-byte ZERO-PUSH AVX2+BMI2 leaf tokenizer: handles `' '`, `'\n'`
    /// (including blank lines `\n\n` + 32B space/tab indent), ALL simple punctuators,
    /// AND 32B AVX2 + BMI2 `bzhi` identifiers/keywords!
    /// Uses a single monomorphic function pointer (`callq *0x20(%rdi)`) on default
    /// builds so there are ZERO `cmpb has_avx2` branches or fallback stubs in L1i!
    #[inline(always)]
    pub fn advance_into(&mut self, out: &mut Token) -> TokenKind {
        #[cfg(all(
            target_arch = "x86_64",
            target_feature = "avx2",
            target_feature = "bmi1",
            target_feature = "bmi2"
        ))]
        {
            unsafe { self.advance_into_avx2(out) }
        }
        #[cfg(all(
            target_arch = "x86_64",
            not(all(
                target_feature = "avx2",
                target_feature = "bmi1",
                target_feature = "bmi2"
            ))
        ))]
        {
            unsafe { (self.advance_fn)(self, out) }
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            self.advance_into_fallback(out)
        }
    }

    #[cfg(all(
        target_arch = "x86_64",
        not(all(
            target_feature = "avx2",
            target_feature = "bmi1",
            target_feature = "bmi2"
        ))
    ))]
    #[cold]
    #[inline(never)]
    unsafe fn advance_into_fallback_trampoline(&mut self, out: &mut Token) -> TokenKind {
        self.advance_into_fallback(out)
    }

    /// Cold tail-call target for verifying the `of` tail of `instanceof` (<0.05% of tokens).
    /// Reads `start`/`end`/`flags` from `*out` (already populated) so `advance_into_avx2`
    /// keeps ZERO live registers across keyword lookup and stays 100% ZERO-PUSH!
    #[cfg(target_arch = "x86_64")]
    #[cold]
    #[inline(never)]
    fn finish_instanceof_into(&mut self, out: &mut Token) -> TokenKind {
        let ptr = unsafe { self.source.as_ptr().add(out.start as usize) };
        let kind =
            if unsafe { ptr.add(8).cast::<u16>().read_unaligned() } == u16::from_le_bytes(*b"of") {
                TokenKind::Instanceof
            } else {
                TokenKind::Ident
            };
        out.kind = kind;
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    /// Cold tail-call target for verifying tail bytes (`8..len`) of the 9 >8-byte TS keywords.
    #[cfg(target_arch = "x86_64")]
    #[cold]
    #[inline(never)]
    fn finish_ts_long_kw_into(&mut self, out: &mut Token, candidate: TokenKind) -> TokenKind {
        let ptr = unsafe { self.source.as_ptr().add(out.start as usize) };
        let kind = unsafe { verify_ts_long_keyword_tail(ptr, candidate) };
        out.kind = kind;
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2", enable = "bmi1", enable = "bmi2")]
    #[inline(never)]
    unsafe fn advance_into_avx2(&mut self, out: &mut Token) -> TokenKind {
        use std::arch::x86_64::*;
        let base = self.source.as_ptr();
        let safe_end = self.safe_end;
        let mut pos = self.cursor as usize;
        if pos >= safe_end {
            return self.advance_tail_into(out, pos);
        }
        let mut byte = unsafe { *base.add(pos) };
        let mut flags = 0u8;
        if byte == b' ' {
            pos += 1;
            byte = unsafe { *base.add(pos) };
        } else if byte == b'\n' {
            flags = TokenFlags::LINE_BREAK_BEFORE;
            loop {
                pos += 1;
                if pos >= safe_end {
                    return self.scan_trivia_and_token_into(
                        out,
                        pos,
                        unsafe { *base.add(pos) },
                        flags,
                    );
                }
                // Skip up to 31 spaces OR tabs (`' '` | `'\t'`) in 6 AVX2 instructions!
                let non_ws = unsafe {
                    let chunk = _mm256_loadu_si256(base.add(pos).cast::<__m256i>());
                    let is_sp = _mm256_cmpeq_epi8(chunk, _mm256_set1_epi8(b' ' as i8));
                    let is_tab = _mm256_cmpeq_epi8(chunk, _mm256_set1_epi8(b'\t' as i8));
                    !(_mm256_movemask_epi8(_mm256_or_si256(is_sp, is_tab)) as u32)
                };
                if non_ws != 0 {
                    pos += non_ws.trailing_zeros() as usize;
                    if pos >= safe_end {
                        return self.scan_trivia_and_token_into(
                            out,
                            pos,
                            unsafe { *base.add(pos) },
                            flags,
                        );
                    }
                    byte = unsafe { *base.add(pos) };
                    if byte != b'\n' {
                        break;
                    }
                } else {
                    return self.scan_trivia_and_token_into(
                        out,
                        pos + 31,
                        unsafe { *base.add(pos + 31) },
                        flags,
                    );
                }
            }
        }

        let fast = FAST_KIND.0[byte as usize];
        if fast == TokenKind::Ident as u8 {
            let mask = unsafe { ident_stop_mask_32_avx2(base.add(pos + 1)) };
            if mask != 0 {
                let len = 1 + mask.trailing_zeros() as usize;
                let end = pos + len;
                let stop = unsafe { *base.add(end) };
                if !needs_slow_ident_scan(stop) {
                    let start = pos as u32;
                    let end32 = end as u32;
                    // Store cursor/start/end/flags BEFORE keyword lookup to free 3 caller-saved
                    // registers (`end`, `flags`, `pos`) -> ZERO `pushq`/`popq` in `advance_into_avx2`!
                    self.cursor = end32;
                    out.start = start;
                    out.end = end32;
                    out.flags = flags;
                    let kind = unsafe {
                        classify_ident_or_keyword_len32_bmi2::<IS_TS>(base.add(pos), len)
                    };
                    if IS_TS {
                        if kind != TokenKind::Ident && len > 8 {
                            return self.finish_ts_long_kw_into(out, kind);
                        }
                    } else if kind == TokenKind::Instanceof {
                        return self.finish_instanceof_into(out);
                    }
                    out.kind = kind;
                    if C::COLLECT_TOKENS {
                        self.tokens.push(*out);
                    }
                    return kind;
                }
            }
            return self.scan_ident_long_or_slow_into(out, pos as u32, flags);
        }
        if fast != 0 {
            let start = pos as u32;
            let end = start + 1;
            let kind = unsafe { core::mem::transmute::<u8, TokenKind>(fast) };
            self.cursor = end;
            *out = Token::new(kind, start, end, flags);
            if C::COLLECT_TOKENS {
                self.tokens.push(*out);
            }
            return kind;
        }
        self.scan_non_trivial_into(out, pos, byte, flags)
    }

    #[cfg(not(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        target_feature = "bmi1",
        target_feature = "bmi2"
    )))]
    #[cold]
    #[inline(never)]
    fn advance_into_fallback(&mut self, out: &mut Token) -> TokenKind {
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let mut pos = self.cursor as usize;
        if pos >= src_len {
            return self.scan_trivia_and_token_into(out, pos, 0, 0);
        }
        let mut byte = unsafe { *base.add(pos) };
        let mut flags = 0u8;
        if byte == b' ' {
            pos += 1;
            if pos >= src_len {
                return self.scan_trivia_and_token_into(out, pos, 0, 0);
            }
            byte = unsafe { *base.add(pos) };
        }
        if byte == b'\n' {
            flags = TokenFlags::LINE_BREAK_BEFORE;
            pos = skip_lf_indent(src, pos + 1);
            if pos >= src_len {
                return self.scan_trivia_and_token_into(out, pos, 0, flags);
            }
            byte = unsafe { *base.add(pos) };
        }
        let fast = FAST_KIND.0[byte as usize];
        if fast == TokenKind::Ident as u8 {
            if pos + 17 <= src_len {
                let mask = unsafe { ident_stop_mask_16(base.add(pos + 1)) };
                if mask != 0 {
                    let len = 1 + mask.trailing_zeros() as usize;
                    let end = pos + len;
                    let stop = unsafe { *base.add(end) };
                    if !needs_slow_ident_scan(stop) {
                        let start = pos as u32;
                        let kind = classify_ident_or_keyword(src, start, end as u32, IS_TS);
                        self.cursor = end as u32;
                        *out = Token::new(kind, start, end as u32, flags);
                        if C::COLLECT_TOKENS {
                            self.tokens.push(*out);
                        }
                        return kind;
                    }
                }
            }
            return self.scan_ident_long_or_slow_into(out, pos as u32, flags);
        }
        if fast != 0 {
            let start = pos as u32;
            let end = start + 1;
            let kind = unsafe { core::mem::transmute::<u8, TokenKind>(fast) };
            self.cursor = end;
            *out = Token::new(kind, start, end, flags);
            if C::COLLECT_TOKENS {
                self.tokens.push(*out);
            }
            return kind;
        }
        self.scan_non_trivial_into(out, pos, byte, flags)
    }

    #[cold]
    #[inline(never)]
    fn advance_tail_into(&mut self, out: &mut Token, pos: usize) -> TokenKind {
        let src = self.source;
        if pos >= src.len() {
            return self.scan_trivia_and_token_into(out, pos, 0, 0);
        }
        let byte = unsafe { *src.as_ptr().add(pos) };
        self.scan_trivia_and_token_into(out, pos, byte, 0)
    }

    /// Specialized advance after `;` / `{` / `}`: delegates to `advance_into`
    /// which handles `\n` + 32B indent inline in ONE unified leaf function!
    #[inline(always)]
    pub fn advance_after_semi_into(&mut self, out: &mut Token) -> TokenKind {
        self.advance_into(out)
    }

    #[inline(never)]
    fn scan_ident_long_or_slow_into(
        &mut self,
        out: &mut Token,
        start: u32,
        flags: u8,
    ) -> TokenKind {
        let src = self.source;
        if let Some(end) = scan_ident_end_fast(src, start as usize) {
            let kind = classify_ident_or_keyword(src, start, end, IS_TS);
            self.cursor = end;
            *out = Token::new(kind, start, end, flags);
            if C::COLLECT_TOKENS {
                self.tokens.push(*out);
            }
            return kind;
        }
        self.cursor = start;
        let (kind, f, end) = self.scan_slow_ident_or_keyword(flags, false);
        self.cursor = end;
        *out = Token::new(kind, start, end, f);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    /// 6-instruction inline fast path for immediately attached 1-byte simple punctuators
    /// (`;`, `)`, `,`, `[`, `]`, `:`, `{`, `}`, `(`) with zero leading whitespace.
    /// Eliminates ~350k+ calls to `advance_into` at expression/argument/statement boundaries!
    #[inline(always)]
    pub fn try_eat_immediate_punct(&mut self, out: &mut Token) -> Option<TokenKind> {
        if C::COLLECT_TOKENS {
            return None;
        }
        let pos = self.cursor as usize;
        if pos < self.source.len() {
            let b = unsafe { *self.source.as_ptr().add(pos) };
            let fast = FAST_KIND.0[b as usize];
            if fast.wrapping_sub(1) < (TokenKind::Ident as u8 - 1) {
                let kind = unsafe { core::mem::transmute::<u8, TokenKind>(fast) };
                let start = pos as u32;
                let end = start + 1;
                self.cursor = end;
                *out = Token::new(kind, start, end, 0);
                return Some(kind);
            }
        }
        None
    }

    /// Ultra-fast 1-load peek of the immediate byte at `self.cursor` (returns 0 at EOF
    /// or when `C::COLLECT_TOKENS` is enabled so callers can branch cleanly without
    /// bypassing token collection).
    #[inline(always)]
    pub fn peek_immediate_byte(&self) -> u8 {
        if C::COLLECT_TOKENS {
            return 0;
        }
        let pos = self.cursor as usize;
        if pos < self.source.len() {
            unsafe { *self.source.as_ptr().add(pos) }
        } else {
            0
        }
    }

    /// Advances `self.cursor` by `n` bytes directly (caller verified non-trivia ASCII).
    #[inline(always)]
    pub fn skip_bytes_unchecked(&mut self, n: u32) {
        self.cursor += n;
    }

    /// Fast direct consumption of optional single space + expected ASCII byte `expected`
    /// (e.g. `if (`, `while (`, `for (`, `switch (`, `catch (`) followed by advancing
    /// directly to the next token in ONE `advance_into` call instead of two!
    #[inline(always)]
    pub fn try_eat_expected_byte(&mut self, expected: u8) -> Option<u32> {
        if C::COLLECT_TOKENS {
            return None;
        }
        let src = self.source;
        let base = src.as_ptr();
        let len = src.len();
        let mut pos = self.cursor as usize;
        if pos >= len {
            return None;
        }
        let mut b = unsafe { *base.add(pos) };
        if b == b' ' {
            pos += 1;
            if pos >= len {
                return None;
            }
            b = unsafe { *base.add(pos) };
        }
        if b == expected {
            let end = (pos + 1) as u32;
            self.cursor = end;
            Some(end)
        } else {
            None
        }
    }

    /// Fast direct consumption of optional single space + `=` (ONLY single `=`, NOT `==` or `=>`).
    /// Eliminates `advance_into` + `scan_non_trivial_into` for `x = expr` statements!
    #[inline(always)]
    pub fn try_eat_space_eq(&mut self) -> Option<u32> {
        if C::COLLECT_TOKENS {
            return None;
        }
        let base = self.source.as_ptr();
        let mut pos = self.cursor as usize;
        if pos + 2 >= self.source.len() {
            return None;
        }
        let mut b = unsafe { *base.add(pos) };
        if b == b' ' {
            pos += 1;
            b = unsafe { *base.add(pos) };
        }
        if b == b'=' {
            let b1 = unsafe { *base.add(pos + 1) };
            if b1 != b'=' && b1 != b'>' {
                let end = (pos + 1) as u32;
                self.cursor = end;
                return Some(end);
            }
        }
        None
    }

    /// Direct raw ASCII identifier scanner (skips 0/1 space, scans ident with AVX2/SSE2,
    /// ZERO `KEYWORD_TABLE` lookup!) for grammar positions that expect an identifier
    /// (`var x`, `function f(a, b)`, `{ key: val }`).
    /// Returns `Some((start, end, next_byte))` where `self.cursor == end`.
    #[inline(always)]
    pub fn try_scan_raw_ident(&mut self) -> Option<(u32, u32, u8)> {
        if C::COLLECT_TOKENS {
            return None;
        }
        #[cfg(target_arch = "x86_64")]
        if self.has_avx2_bmi2() {
            return unsafe { self.try_scan_raw_ident_avx2() };
        }
        self.try_scan_raw_ident_fallback()
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2", enable = "bmi1")]
    #[inline(never)]
    unsafe fn try_scan_raw_ident_avx2(&mut self) -> Option<(u32, u32, u8)> {
        let base = self.source.as_ptr();
        let src_len = self.source.len();
        let mut pos = self.cursor as usize;
        if pos >= self.safe_end {
            return self.try_scan_raw_ident_fallback();
        }
        let mut byte = unsafe { *base.add(pos) };
        if byte == b' ' {
            pos += 1;
            byte = unsafe { *base.add(pos) };
        }
        if FAST_KIND.0[byte as usize] != TokenKind::Ident as u8 {
            return None;
        }
        let start = pos as u32;
        let mask = unsafe { ident_stop_mask_32_avx2(base.add(pos + 1)) };
        let end = if mask != 0 {
            let e = pos + 1 + mask.trailing_zeros() as usize;
            let stop = unsafe { *base.add(e) };
            if needs_slow_ident_scan(stop) {
                return None;
            }
            self.cursor = e as u32;
            return Some((start, e as u32, stop));
        } else {
            unsafe { scan_ident_end_avx2(base, src_len, pos)? }
        };
        self.cursor = end;
        let next_b = peek_byte(base, src_len, end as usize);
        Some((start, end, next_b))
    }

    #[cold]
    #[inline(never)]
    fn try_scan_raw_ident_fallback(&mut self) -> Option<(u32, u32, u8)> {
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let mut pos = self.cursor as usize;
        if pos >= src_len {
            return None;
        }
        let mut byte = unsafe { *base.add(pos) };
        if byte == b' ' {
            pos += 1;
            if pos >= src_len {
                return None;
            }
            byte = unsafe { *base.add(pos) };
        }
        if FAST_KIND.0[byte as usize] != TokenKind::Ident as u8 {
            return None;
        }
        let start = pos as u32;
        let end = scan_ident_end_fast(src, pos)?;
        self.cursor = end;
        let next_b = peek_byte(base, src_len, end as usize);
        Some((start, end, next_b))
    }

    /// Ultra-fast 2-instruction check whether the cursor is immediately at `.`
    /// (no whitespace, no token collection), allowing `a.b` to skip lexing `.`!
    #[inline(always)]
    pub fn is_at_immediate_dot(&self) -> bool {
        if C::COLLECT_TOKENS {
            return false;
        }
        let pos = self.cursor as usize;
        pos + 1 < self.source.len() && unsafe { *self.source.as_ptr().add(pos) } == b'.'
    }

    /// Consumes an immediate `.ident` starting at `self.cursor` (pointing at `.`).
    #[inline(never)]
    pub fn try_consume_dot_prop(&mut self) -> Option<(u32, u32, bool)> {
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let pos = self.cursor as usize + 1; // skip `.`
        if pos >= src_len {
            return None;
        }
        let byte = unsafe { *base.add(pos) };
        if FAST_KIND.0[byte as usize] != TokenKind::Ident as u8 {
            return None;
        }
        let start = pos as u32;
        let end = scan_ident_end_fast(src, pos)?;
        let next_is_dot = (end as usize) < src_len
            && unsafe { *base.add(end as usize) } == b'.'
            && peek_byte(base, src_len, end as usize + 1) != b'.';
        self.cursor = if next_is_dot { end + 1 } else { end };
        Some((start, end, next_is_dot))
    }

    /// Fused `.prop` fast scanner immediately after a `.` token.
    #[inline(never)]
    pub fn try_scan_fused_property_name(&mut self) -> Option<(u32, u32, bool)> {
        if C::COLLECT_TOKENS {
            return None;
        }
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let pos = self.cursor as usize;
        if pos >= src_len {
            return None;
        }
        let byte = unsafe { *base.add(pos) };
        if FAST_KIND.0[byte as usize] != TokenKind::Ident as u8 {
            return None;
        }
        let start = pos as u32;
        let end = scan_ident_end_fast(src, pos)?;
        let next_is_dot = (end as usize) < src_len
            && unsafe { *base.add(end as usize) } == b'.'
            && peek_byte(base, src_len, end as usize + 1) != b'.';
        self.cursor = if next_is_dot { end + 1 } else { end };
        Some((start, end, next_is_dot))
    }

    /// Context-specialized fast path for property names immediately after `.`
    #[inline]
    pub fn advance_property_name_into(&mut self, out: &mut Token) -> TokenKind {
        let src = self.source;
        let pos = self.cursor as usize;
        if pos < src.len() {
            let byte = unsafe { *src.as_ptr().add(pos) };
            if FAST_KIND.0[byte as usize] == TokenKind::Ident as u8
                && let Some(end) = scan_ident_end_fast(src, pos)
            {
                let start = pos as u32;
                let kind = if C::COLLECT_TOKENS {
                    classify_ident_or_keyword(src, start, end, IS_TS)
                } else {
                    TokenKind::Ident
                };
                self.cursor = end;
                *out = Token::new(kind, start, end, 0);
                if C::COLLECT_TOKENS {
                    self.tokens.push(*out);
                }
                return kind;
            }
        }
        self.advance_into(out)
    }

    /// Convenience returning a `Token` (used for infrequent lookahead `peek_token`).
    #[inline]
    pub fn next_token(&mut self) -> Token {
        let mut tok = Token::new(self.prev_kind, self.prev_end, self.prev_end, 0);
        self.advance_into(&mut tok);
        tok
    }

    #[cold]
    #[inline(never)]
    fn finish_eof_into(&mut self, out: &mut Token, pos: u32, flags: u8) -> TokenKind {
        if self.pending_comment_start < self.comments.len() {
            self.attach_pending_comments(pos);
        }
        self.cursor = pos;
        self.prev_kind = TokenKind::Eof;
        self.prev_end = pos;
        *out = Token::new(TokenKind::Eof, pos, pos, flags);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        TokenKind::Eof
    }

    #[inline(never)]
    fn scan_trivia_and_token_into(
        &mut self,
        out: &mut Token,
        mut pos: usize,
        mut byte: u8,
        mut flags: u8,
    ) -> TokenKind {
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        if pos >= src_len {
            return self.finish_eof_into(out, pos as u32, flags);
        }
        let prev_kind = out.kind;
        let prev_end = out.end;
        self.prev_kind = prev_kind;
        self.prev_end = prev_end;

        loop {
            match byte {
                b' ' => {
                    pos = skip_spaces_swar(src, pos + 1);
                }
                b'\n' => {
                    flags = TokenFlags::LINE_BREAK_BEFORE;
                    pos = skip_lf_indent(src, pos + 1);
                }
                b'\t' | 0x0B | 0x0C => {
                    pos += 1;
                    while pos < src_len && unsafe { *base.add(pos) } == b'\t' {
                        pos += 1;
                    }
                }
                b'\r' => {
                    flags = TokenFlags::LINE_BREAK_BEFORE;
                    pos += 1;
                    if pos < src_len && unsafe { *base.add(pos) } == b'\n' {
                        pos += 1;
                    }
                }
                b'/' if pos + 1 < src_len
                    && matches!(unsafe { *base.add(pos + 1) }, b'/' | b'*') =>
                {
                    let mut lb = (flags & TokenFlags::LINE_BREAK_BEFORE) != 0;
                    if !self.scan_comment_trivia(&mut pos, &mut lb) {
                        let err_pos = self.cursor;
                        if self.pending_comment_start < self.comments.len() {
                            self.attach_pending_comments(err_pos);
                        }
                        *out = Token::new(TokenKind::Invalid, err_pos, err_pos, flags);
                        if C::COLLECT_TOKENS {
                            self.tokens.push(*out);
                        }
                        return TokenKind::Invalid;
                    }
                    if lb {
                        flags = TokenFlags::LINE_BREAK_BEFORE;
                    }
                }
                _ if byte >= 0x80 => {
                    if let Some((adv, is_lb)) = check_unicode_trivia(src, pos) {
                        pos += adv;
                        if is_lb {
                            flags = TokenFlags::LINE_BREAK_BEFORE;
                        }
                    } else {
                        break;
                    }
                }
                _ => break,
            }
            if pos >= src_len {
                return self.finish_eof_into(out, pos as u32, flags);
            }
            byte = unsafe { *base.add(pos) };
        }

        let start = pos as u32;
        if self.pending_comment_start < self.comments.len() {
            self.attach_pending_comments(start);
        }

        let fast = FAST_KIND.0[byte as usize];
        if fast == TokenKind::Ident as u8 {
            let end_opt = {
                #[cfg(target_arch = "x86_64")]
                if self.has_avx2_bmi2() {
                    unsafe { scan_ident_end_avx2(base, src_len, pos) }
                } else {
                    scan_ident_end_fast(src, pos)
                }
                #[cfg(not(target_arch = "x86_64"))]
                {
                    scan_ident_end_fast(src, pos)
                }
            };
            if let Some(end) = end_opt {
                let kind = classify_ident_or_keyword(src, start, end, IS_TS);
                self.cursor = end;
                *out = Token::new(kind, start, end, flags);
                if C::COLLECT_TOKENS {
                    self.tokens.push(*out);
                }
                return kind;
            }
            self.cursor = start;
            let (kind, f, end) = self.scan_slow_ident_or_keyword(flags, false);
            self.cursor = end;
            *out = Token::new(kind, start, end, f);
            if C::COLLECT_TOKENS {
                self.tokens.push(*out);
            }
            return kind;
        }
        if fast != 0 {
            let end = start + 1;
            let kind = unsafe { core::mem::transmute::<u8, TokenKind>(fast) };
            self.cursor = end;
            *out = Token::new(kind, start, end, flags);
            if C::COLLECT_TOKENS {
                self.tokens.push(*out);
            }
            return kind;
        }

        self.scan_non_trivial_into(out, pos, byte, flags)
    }

    /// Fast scanner for operators, `.`, short strings, and decimal integers.
    /// Uses a single `pos + 4 <= src_len` guard so every multi-byte operator peek
    /// compiles to a single unchecked load!
    #[inline(never)]
    fn scan_non_trivial_into(
        &mut self,
        out: &mut Token,
        pos: usize,
        byte: u8,
        flags: u8,
    ) -> TokenKind {
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let start = pos as u32;
        if pos + 4 > src_len {
            return self.scan_non_trivial_tail(out, pos, byte, flags);
        }
        let kind: TokenKind;
        let end: u32;

        if byte.wrapping_sub(b'0') <= 9 {
            let mut p = pos + 1;
            if byte != b'0' {
                while p < src_len && unsafe { *base.add(p) }.is_ascii_digit() {
                    p += 1;
                }
            }
            let next = peek_byte(base, src_len, p);
            if next != b'.' && IDENT_CLASS[next as usize] == 0 {
                let e = p as u32;
                self.cursor = e;
                *out = Token::new(TokenKind::DecimalInt, start, e, flags);
                if C::COLLECT_TOKENS {
                    self.tokens.push(*out);
                }
                return TokenKind::DecimalInt;
            }
            return self.scan_rare_token_into(out, pos, byte, flags);
        }

        let b1 = unsafe { *base.add(pos + 1) };
        match byte {
            b'=' => {
                if b1 == b'=' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::EqEqEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::EqEq;
                        end = start + 2;
                    }
                } else if b1 == b'>' {
                    kind = TokenKind::Arrow;
                    end = start + 2;
                } else {
                    kind = TokenKind::Eq;
                    end = start + 1;
                }
            }
            b'"' | b'\'' => {
                return self.scan_string_fast_into(out, pos, byte, flags);
            }
            b'.' => {
                if b1 != b'.' && !b1.is_ascii_digit() {
                    kind = TokenKind::Dot;
                    end = start + 1;
                } else {
                    return self.scan_rare_token_into(out, pos, byte, flags);
                }
            }
            b'/' => {
                if b1 == b'/' || b1 == b'*' {
                    return self.scan_trivia_and_token_into(out, pos, byte, flags);
                }
                if b1 == b'=' {
                    kind = TokenKind::SlashEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::Slash;
                    end = start + 1;
                }
            }
            b'!' => {
                if b1 == b'=' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::NotEqEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::NotEq;
                        end = start + 2;
                    }
                } else {
                    kind = TokenKind::Bang;
                    end = start + 1;
                }
            }
            b'+' => {
                if b1 == b'+' {
                    kind = TokenKind::PlusPlus;
                    end = start + 2;
                } else if b1 == b'=' {
                    kind = TokenKind::PlusEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::Plus;
                    end = start + 1;
                }
            }
            b'-' => {
                if b1 == b'-' {
                    if unsafe { *base.add(pos + 2) } == b'>' && self.allow_html_comments {
                        return self.scan_rare_token_into(out, pos, byte, flags);
                    }
                    kind = TokenKind::MinusMinus;
                    end = start + 2;
                } else if b1 == b'=' {
                    kind = TokenKind::MinusEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::Minus;
                    end = start + 1;
                }
            }
            b'*' => {
                if b1 == b'*' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::StarStarEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::StarStar;
                        end = start + 2;
                    }
                } else if b1 == b'=' {
                    kind = TokenKind::StarEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::Star;
                    end = start + 1;
                }
            }
            b'%' => {
                if b1 == b'=' {
                    kind = TokenKind::PercentEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::Percent;
                    end = start + 1;
                }
            }
            b'&' => {
                if b1 == b'&' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::AndEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::And;
                        end = start + 2;
                    }
                } else if b1 == b'=' {
                    kind = TokenKind::BitAndEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::BitAnd;
                    end = start + 1;
                }
            }
            b'|' => {
                if b1 == b'|' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::OrEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::Or;
                        end = start + 2;
                    }
                } else if b1 == b'=' {
                    kind = TokenKind::BitOrEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::BitOr;
                    end = start + 1;
                }
            }
            b'^' => {
                if b1 == b'=' {
                    kind = TokenKind::BitXorEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::BitXor;
                    end = start + 1;
                }
            }
            b'<' => {
                if b1 == b'<' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::LShiftEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::LShift;
                        end = start + 2;
                    }
                } else if b1 == b'=' {
                    kind = TokenKind::LtEq;
                    end = start + 2;
                } else if b1 == b'!' && self.allow_html_comments {
                    return self.scan_rare_token_into(out, pos, byte, flags);
                } else {
                    kind = TokenKind::Lt;
                    end = start + 1;
                }
            }
            b'>' => {
                if b1 == b'>' {
                    let b2 = unsafe { *base.add(pos + 2) };
                    if b2 == b'>' {
                        if unsafe { *base.add(pos + 3) } == b'=' {
                            kind = TokenKind::URShiftEq;
                            end = start + 4;
                        } else {
                            kind = TokenKind::URShift;
                            end = start + 3;
                        }
                    } else if b2 == b'=' {
                        kind = TokenKind::RShiftEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::RShift;
                        end = start + 2;
                    }
                } else if b1 == b'=' {
                    kind = TokenKind::GtEq;
                    end = start + 2;
                } else {
                    kind = TokenKind::Gt;
                    end = start + 1;
                }
            }
            b'?' => {
                if b1 == b'?' {
                    if unsafe { *base.add(pos + 2) } == b'=' {
                        kind = TokenKind::NullishEq;
                        end = start + 3;
                    } else {
                        kind = TokenKind::Nullish;
                        end = start + 2;
                    }
                } else if b1 == b'.' && !unsafe { *base.add(pos + 2) }.is_ascii_digit() {
                    kind = TokenKind::OptionalChain;
                    end = start + 2;
                } else {
                    kind = TokenKind::Question;
                    end = start + 1;
                }
            }
            0..=b' ' => {
                return self.scan_trivia_and_token_into(out, pos, byte, flags);
            }
            _ => {
                return self.scan_rare_token_into(out, pos, byte, flags);
            }
        }

        self.cursor = end;
        *out = Token::new(kind, start, end, flags);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    #[cold]
    #[inline(never)]
    fn scan_non_trivial_tail(
        &mut self,
        out: &mut Token,
        pos: usize,
        byte: u8,
        flags: u8,
    ) -> TokenKind {
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let start = pos as u32;
        let b1 = peek_byte(base, src_len, pos + 1);
        let b2 = peek_byte(base, src_len, pos + 2);
        let b3 = peek_byte(base, src_len, pos + 3);
        let (kind, end) = match byte {
            b'0'..=b'9' => return self.scan_rare_token_into(out, pos, byte, flags),
            b'"' | b'\'' => return self.scan_string_long_into(out, pos, byte, flags),
            b'=' => match (b1, b2) {
                (b'=', b'=') => (TokenKind::EqEqEq, start + 3),
                (b'=', _) => (TokenKind::EqEq, start + 2),
                (b'>', _) => (TokenKind::Arrow, start + 2),
                _ => (TokenKind::Eq, start + 1),
            },
            b'.' => {
                if b1 != b'.' && !b1.is_ascii_digit() {
                    (TokenKind::Dot, start + 1)
                } else {
                    return self.scan_rare_token_into(out, pos, byte, flags);
                }
            }
            b'/' => {
                if b1 == b'/' || b1 == b'*' {
                    return self.scan_trivia_and_token_into(out, pos, byte, flags);
                }
                if b1 == b'=' {
                    (TokenKind::SlashEq, start + 2)
                } else {
                    (TokenKind::Slash, start + 1)
                }
            }
            b'!' => match (b1, b2) {
                (b'=', b'=') => (TokenKind::NotEqEq, start + 3),
                (b'=', _) => (TokenKind::NotEq, start + 2),
                _ => (TokenKind::Bang, start + 1),
            },
            b'+' => match b1 {
                b'+' => (TokenKind::PlusPlus, start + 2),
                b'=' => (TokenKind::PlusEq, start + 2),
                _ => (TokenKind::Plus, start + 1),
            },
            b'-' => match b1 {
                b'-' => {
                    if b2 == b'>' && self.allow_html_comments {
                        return self.scan_rare_token_into(out, pos, byte, flags);
                    }
                    (TokenKind::MinusMinus, start + 2)
                }
                b'=' => (TokenKind::MinusEq, start + 2),
                _ => (TokenKind::Minus, start + 1),
            },
            b'*' => match (b1, b2) {
                (b'*', b'=') => (TokenKind::StarStarEq, start + 3),
                (b'*', _) => (TokenKind::StarStar, start + 2),
                (b'=', _) => (TokenKind::StarEq, start + 2),
                _ => (TokenKind::Star, start + 1),
            },
            b'%' => {
                if b1 == b'=' {
                    (TokenKind::PercentEq, start + 2)
                } else {
                    (TokenKind::Percent, start + 1)
                }
            }
            b'&' => match (b1, b2) {
                (b'&', b'=') => (TokenKind::AndEq, start + 3),
                (b'&', _) => (TokenKind::And, start + 2),
                (b'=', _) => (TokenKind::BitAndEq, start + 2),
                _ => (TokenKind::BitAnd, start + 1),
            },
            b'|' => match (b1, b2) {
                (b'|', b'=') => (TokenKind::OrEq, start + 3),
                (b'|', _) => (TokenKind::Or, start + 2),
                (b'=', _) => (TokenKind::BitOrEq, start + 2),
                _ => (TokenKind::BitOr, start + 1),
            },
            b'^' => {
                if b1 == b'=' {
                    (TokenKind::BitXorEq, start + 2)
                } else {
                    (TokenKind::BitXor, start + 1)
                }
            }
            b'<' => match (b1, b2) {
                (b'<', b'=') => (TokenKind::LShiftEq, start + 3),
                (b'<', _) => (TokenKind::LShift, start + 2),
                (b'=', _) => (TokenKind::LtEq, start + 2),
                (b'!', _) if self.allow_html_comments => {
                    return self.scan_rare_token_into(out, pos, byte, flags);
                }
                _ => (TokenKind::Lt, start + 1),
            },
            b'>' => match (b1, b2, b3) {
                (b'>', b'>', b'=') => (TokenKind::URShiftEq, start + 4),
                (b'>', b'>', _) => (TokenKind::URShift, start + 3),
                (b'>', b'=', _) => (TokenKind::RShiftEq, start + 3),
                (b'>', _, _) => (TokenKind::RShift, start + 2),
                (b'=', _, _) => (TokenKind::GtEq, start + 2),
                _ => (TokenKind::Gt, start + 1),
            },
            b'?' => match (b1, b2) {
                (b'?', b'=') => (TokenKind::NullishEq, start + 3),
                (b'?', _) => (TokenKind::Nullish, start + 2),
                (b'.', _) if !b2.is_ascii_digit() => (TokenKind::OptionalChain, start + 2),
                _ => (TokenKind::Question, start + 1),
            },
            0..=b' ' => return self.scan_trivia_and_token_into(out, pos, byte, flags),
            _ => return self.scan_rare_token_into(out, pos, byte, flags),
        };
        self.cursor = end;
        *out = Token::new(kind, start, end, flags);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    /// Runtime-dispatched 32-byte AVX2 (or 16-byte SSE2) fast scanner for short string literals!
    #[inline(always)]
    fn scan_string_fast_into(
        &mut self,
        out: &mut Token,
        pos: usize,
        byte: u8,
        flags: u8,
    ) -> TokenKind {
        #[cfg(target_arch = "x86_64")]
        if self.has_avx2_bmi2() {
            return unsafe { self.scan_string_fast_avx2(out, pos, byte, flags) };
        }
        self.scan_string_fast_fallback(out, pos, byte, flags)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2", enable = "bmi1")]
    #[inline(never)]
    unsafe fn scan_string_fast_avx2(
        &mut self,
        out: &mut Token,
        pos: usize,
        byte: u8,
        flags: u8,
    ) -> TokenKind {
        use std::arch::x86_64::*;
        let base = self.source.as_ptr();
        let src_len = self.source.len();
        let mut p = pos + 1;
        if p + 32 <= src_len {
            let v_quote = _mm256_set1_epi8(byte as i8);
            let v_bs = _mm256_set1_epi8(b'\\' as i8);
            let v_lf = _mm256_set1_epi8(b'\n' as i8);
            let v_cr = _mm256_set1_epi8(b'\r' as i8);
            while p + 32 <= src_len {
                let mask = unsafe {
                    let chunk = _mm256_loadu_si256(base.add(p).cast::<__m256i>());
                    let m_quote = _mm256_cmpeq_epi8(chunk, v_quote);
                    let m_bs = _mm256_cmpeq_epi8(chunk, v_bs);
                    let m_lf = _mm256_cmpeq_epi8(chunk, v_lf);
                    let m_cr = _mm256_cmpeq_epi8(chunk, v_cr);
                    let any = _mm256_or_si256(
                        _mm256_or_si256(m_quote, m_bs),
                        _mm256_or_si256(m_lf, m_cr),
                    );
                    _mm256_movemask_epi8(any) as u32
                };
                if mask != 0 {
                    let hit = p + mask.trailing_zeros() as usize;
                    if unsafe { *base.add(hit) } == byte {
                        let start = pos as u32;
                        let end = (hit + 1) as u32;
                        self.cursor = end;
                        *out = Token::new(TokenKind::Str, start, end, flags);
                        if C::COLLECT_TOKENS {
                            self.tokens.push(*out);
                        }
                        return TokenKind::Str;
                    }
                    // Hit `\`, `\n`, or `\r` — delegate to slow escape/error path.
                    break;
                }
                p += 32;
            }
        }
        self.scan_string_long_into(out, pos, byte, flags)
    }

    #[cold]
    #[inline(never)]
    fn scan_string_fast_fallback(
        &mut self,
        out: &mut Token,
        pos: usize,
        byte: u8,
        flags: u8,
    ) -> TokenKind {
        let base = self.source.as_ptr();
        let body = pos + 1;
        #[cfg(target_arch = "x86_64")]
        if body + 16 <= self.source.len() {
            use std::arch::x86_64::*;
            let mask = unsafe {
                let chunk = _mm_loadu_si128(base.add(body).cast::<__m128i>());
                let m_quote = _mm_cmpeq_epi8(chunk, _mm_set1_epi8(byte as i8));
                let m_bs = _mm_cmpeq_epi8(chunk, _mm_set1_epi8(b'\\' as i8));
                let m_lf = _mm_cmpeq_epi8(chunk, _mm_set1_epi8(b'\n' as i8));
                let m_cr = _mm_cmpeq_epi8(chunk, _mm_set1_epi8(b'\r' as i8));
                let any = _mm_or_si128(_mm_or_si128(m_quote, m_bs), _mm_or_si128(m_lf, m_cr));
                _mm_movemask_epi8(any) as u32
            };
            if mask != 0 {
                let hit = body + mask.trailing_zeros() as usize;
                if unsafe { *base.add(hit) } == byte {
                    let start = pos as u32;
                    let end = (hit + 1) as u32;
                    self.cursor = end;
                    *out = Token::new(TokenKind::Str, start, end, flags);
                    if C::COLLECT_TOKENS {
                        self.tokens.push(*out);
                    }
                    return TokenKind::Str;
                }
            }
        }
        self.scan_string_long_into(out, pos, byte, flags)
    }

    /// Outlined handler for strings >= 16 bytes or containing escapes.
    #[inline(never)]
    fn scan_string_long_into(
        &mut self,
        out: &mut Token,
        pos: usize,
        byte: u8,
        mut flags: u8,
    ) -> TokenKind {
        let src = self.source;
        let base = src.as_ptr();
        let start = pos as u32;
        let body = pos + 1;
        let (kind, end) = if let Some(offset) = memchr4(byte, b'\\', b'\n', b'\r', &src[body..]) {
            let hit = body + offset;
            if unsafe { *base.add(hit) } == byte {
                (TokenKind::Str, (hit + 1) as u32)
            } else {
                self.cursor = start;
                let (k, f, e) = self.scan_string_slow(flags);
                flags = f;
                (k, e)
            }
        } else {
            self.cursor = start;
            let (k, f, e) = self.scan_string_slow(flags);
            flags = f;
            (k, e)
        };
        self.cursor = end;
        *out = Token::new(kind, start, end, flags);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    /// Cold handler for floats/hex/bigint, `...`, templates, `#priv`, HTML comments,
    /// and non-ASCII/escaped identifiers so `scan_non_trivial_into` stays a tiny leaf!
    #[cold]
    #[inline(never)]
    fn scan_rare_token_into(
        &mut self,
        out: &mut Token,
        mut pos: usize,
        byte: u8,
        mut flags: u8,
    ) -> TokenKind {
        let prev_kind = out.kind;
        let prev_end = out.end;
        let src = self.source;
        let base = src.as_ptr();
        let src_len = src.len();
        let start = pos as u32;
        let (kind, end) = match byte {
            b'.' => {
                let b1 = peek_byte(base, src_len, pos + 1);
                if b1.is_ascii_digit() {
                    self.cursor = start;
                    let (k, f, e) = self.scan_number(flags);
                    flags = f;
                    (k, e)
                } else if b1 == b'.' && peek_byte(base, src_len, pos + 2) == b'.' {
                    (TokenKind::Spread, start + 3)
                } else {
                    (TokenKind::Dot, start + 1)
                }
            }
            b'0'..=b'9' => {
                self.cursor = start;
                let (k, f, e) = self.scan_number(flags);
                flags = f;
                (k, e)
            }
            b'-' => {
                if ((flags & TokenFlags::LINE_BREAK_BEFORE) != 0 || prev_kind == TokenKind::Eof)
                    && peek_byte(base, src_len, pos + 2) == b'>'
                {
                    self.prev_kind = prev_kind;
                    self.prev_end = prev_end;
                    self.skip_html_line_comment(
                        &mut pos,
                        prev_kind,
                        (flags & TokenFlags::LINE_BREAK_BEFORE) != 0,
                    );
                    self.cursor = pos as u32;
                    return self.advance_into(out);
                }
                (TokenKind::MinusMinus, start + 2)
            }
            b'<' => {
                if peek_byte(base, src_len, pos + 2) == b'-'
                    && peek_byte(base, src_len, pos + 3) == b'-'
                {
                    self.prev_kind = prev_kind;
                    self.prev_end = prev_end;
                    self.skip_html_line_comment(
                        &mut pos,
                        prev_kind,
                        (flags & TokenFlags::LINE_BREAK_BEFORE) != 0,
                    );
                    self.cursor = pos as u32;
                    return self.advance_into(out);
                }
                (TokenKind::Lt, start + 1)
            }
            b'`' => {
                self.cursor = start;
                let (k, f, e) = self.scan_template_start(flags);
                flags = f;
                (k, e)
            }
            b'#' => {
                self.cursor = start;
                let (k, f, e) = self.scan_private_ident(flags);
                flags = f;
                (k, e)
            }
            0x80..=0xFF => {
                if check_unicode_trivia(src, pos).is_some() {
                    return self.scan_trivia_and_token_into(out, pos, byte, flags);
                }
                self.cursor = start;
                let (k, f, e) = self.scan_slow_ident_or_keyword(flags, false);
                flags = f;
                (k, e)
            }
            _ => {
                self.cursor = start;
                let (k, f, e) = self.scan_slow_ident_or_keyword(flags, false);
                flags = f;
                (k, e)
            }
        };
        self.cursor = end;
        *out = Token::new(kind, start, end, flags);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    // =========================================================================
    // Comments & Trivia
    // =========================================================================

    #[cold]
    #[inline(never)]
    fn record_error(&mut self, err: LexicalError, pos: u32) {
        self.last_error = Some((err, pos));
        self.errors.push((err, pos));
    }

    #[inline(never)]
    fn scan_comment_trivia(&mut self, pos: &mut usize, line_break: &mut bool) -> bool {
        let src = self.source;
        let start = *pos as u32;
        if src[*pos + 1] == b'/' {
            let mut p = *pos + 2;
            loop {
                let rest = &src[p..];
                if let Some(off) = memchr3(b'\n', b'\r', 0xE2, rest) {
                    p += off;
                    if src[p] != 0xE2 || unicode_separator_len(src, p) > 0 {
                        break;
                    }
                    p += 1;
                } else {
                    p = src.len();
                    break;
                }
            }
            let trailing = !*line_break && self.prev_kind.can_have_trailing_line_comment();
            self.record_comment(CommentKind::Line, start, p as u32, trailing);
            *pos = p;
            true
        } else {
            let had_line_break = *line_break;
            let body_start = *pos + 2;
            // Single-pass 32-byte AVX2 fast path for inline block comments (e.g. `/* Abstract */`,
            // `/* FunctionType */`): finds `*/` AND checks line terminators in ONE vector!
            #[cfg(target_arch = "x86_64")]
            if self.has_avx2_bmi2()
                && body_start + 33 <= src.len()
                && let Some((end_p, has_lb)) =
                    unsafe { scan_inline_block_comment_avx2(src, body_start, had_line_break) }
            {
                if has_lb {
                    *line_break = true;
                }
                let trailing = !had_line_break
                    && (src.get(end_p) == Some(&b';')
                        || self.prev_kind.can_have_trailing_comment());
                self.record_comment(CommentKind::Block, start, end_p as u32, trailing);
                *pos = end_p;
                return true;
            }
            // Search for `/` instead of `*`! In JSDoc comments (`/** \n * ... \n */`),
            // every line has `*` whereas `/` almost only appears at the closing `*/`.
            let mut p = body_start + 1;
            let mut found_end = false;
            while p < src.len() {
                if let Some(off) = memchr(b'/', &src[p..]) {
                    p += off;
                    if unsafe { *src.as_ptr().add(p - 1) } == b'*' {
                        p += 1;
                        found_end = true;
                        break;
                    }
                    p += 1;
                } else {
                    p = src.len();
                    break;
                }
            }
            if !found_end {
                self.cursor = p as u32;
                self.record_error(LexicalError::UnterminatedMultiLineComment, start);
                return false;
            }
            if !*line_break && contains_line_terminator(&src[body_start..p - 2]) {
                *line_break = true;
            }
            let trailing = !had_line_break
                && (src.get(p) == Some(&b';') || self.prev_kind.can_have_trailing_comment());
            self.record_comment(CommentKind::Block, start, p as u32, trailing);
            *pos = p;
            true
        }
    }

    #[cold]
    #[inline(never)]
    fn skip_html_line_comment(&mut self, pos: &mut usize, prev_kind: TokenKind, line_break: bool) {
        let src = self.source;
        let start = *pos as u32;
        let mut p = *pos + 3;
        while p < src.len() {
            let b = src[p];
            if b == b'\n' || b == b'\r' || (b == 0xE2 && unicode_separator_len(src, p) > 0) {
                break;
            }
            p += 1;
        }
        self.module_mode_errors.push(Span::new(start, p as u32));
        let trailing = !line_break && prev_kind.can_have_trailing_line_comment();
        self.record_comment(CommentKind::Line, start, p as u32, trailing);
        *pos = p;
    }

    #[inline]
    fn record_comment(&mut self, kind: CommentKind, start: u32, end: u32, trailing: bool) {
        match self.comment_mode {
            CommentMode::None => {}
            CommentMode::Flat => {
                let (position, attached_to) = if trailing {
                    (CommentPosition::Trailing, self.prev_end)
                } else {
                    (CommentPosition::Leading, 0)
                };
                self.comments.push(Comment {
                    kind,
                    position,
                    attached_to,
                    span: Span::new(start, end),
                });
            }
            CommentMode::Annotations => {
                if !trailing && is_optimizer_annotation(self.source, start, end) {
                    self.comments.push(Comment {
                        kind,
                        position: CommentPosition::Leading,
                        attached_to: 0,
                        span: Span::new(start, end),
                    });
                }
            }
        }
    }

    #[inline(never)]
    fn attach_pending_comments(&mut self, token_start: u32) {
        for c in &mut self.comments[self.pending_comment_start..] {
            if c.position == CommentPosition::Leading {
                c.attached_to = token_start;
            }
        }
        self.pending_comment_start = self.comments.len();
    }

    // =========================================================================
    // Slow-Path Scanners
    // =========================================================================

    #[cold]
    #[inline(never)]
    fn scan_slow_ident_or_keyword(&mut self, mut flags: u8, is_jsx: bool) -> (TokenKind, u8, u32) {
        let src = self.source;
        let start = self.cursor as usize;
        let mut pos = start;
        let mut has_escape = false;

        if src[pos] == b'\\' {
            if is_jsx {
                self.record_error(
                    LexicalError::JsxIdentifierCannotStartWithBackslash,
                    start as u32,
                );
                return (TokenKind::Invalid, flags, (pos + 1) as u32);
            }
            has_escape = true;
            flags |= TokenFlags::ESCAPED;
            if pos + 1 >= src.len() || src[pos + 1] != b'u' {
                self.record_error(LexicalError::InvalidUnicodeEscape, start as u32);
                return (TokenKind::Invalid, flags, (pos + 1) as u32);
            }
            let Some(parsed) = parse_unicode_escape(src, pos + 2) else {
                self.record_error(LexicalError::InvalidUnicodeEscape, start as u32);
                return (TokenKind::Invalid, flags, (pos + 2) as u32);
            };
            let Some(ch) = parsed.value.to_char() else {
                self.record_error(LexicalError::InvalidIdentifierStart, start as u32);
                return (TokenKind::Invalid, flags, parsed.end as u32);
            };
            if !(ch.is_ascii_alphabetic() || ch == '_' || ch == '$' || can_start_id(ch)) {
                self.record_error(LexicalError::InvalidIdentifierStart, start as u32);
                return (TokenKind::Invalid, flags, parsed.end as u32);
            }
            pos = parsed.end;
        } else if src[pos] < 0x80 {
            let b = src[pos];
            if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
                pos += 1;
            } else {
                self.record_error(LexicalError::InvalidIdentifierStart, start as u32);
                return (TokenKind::Invalid, flags, (pos + 1) as u32);
            }
        } else {
            let Some(cp) = code_point_at(src, pos) else {
                self.record_error(LexicalError::InvalidUtf8, start as u32);
                return (TokenKind::Invalid, flags, (pos + 1) as u32);
            };
            let Some(ch) = cp.value.to_char() else {
                self.record_error(LexicalError::InvalidIdentifierStart, start as u32);
                return (TokenKind::Invalid, flags, (pos + cp.len as usize) as u32);
            };
            if !can_start_id(ch) {
                self.record_error(LexicalError::InvalidIdentifierStart, start as u32);
                return (TokenKind::Invalid, flags, (pos + cp.len as usize) as u32);
            }
            pos += cp.len as usize;
        }

        while pos < src.len() {
            let b = src[pos];
            if is_ident_continue_ascii(b) || (is_jsx && b == b'-') {
                pos += 1;
            } else if b == b'\\' {
                if is_jsx {
                    self.record_error(LexicalError::JsxIdentifierCannotContainEscapes, pos as u32);
                    return (TokenKind::Invalid, flags, (pos + 1) as u32);
                }
                has_escape = true;
                flags |= TokenFlags::ESCAPED;
                if pos + 1 >= src.len() || src[pos + 1] != b'u' {
                    self.record_error(LexicalError::InvalidUnicodeEscape, pos as u32);
                    return (TokenKind::Invalid, flags, (pos + 1) as u32);
                }
                let Some(parsed) = parse_unicode_escape(src, pos + 2) else {
                    self.record_error(LexicalError::InvalidUnicodeEscape, pos as u32);
                    return (TokenKind::Invalid, flags, (pos + 2) as u32);
                };
                let Some(ch) = parsed.value.to_char() else {
                    self.record_error(LexicalError::InvalidIdentifierContinue, pos as u32);
                    return (TokenKind::Invalid, flags, parsed.end as u32);
                };
                if !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || can_continue_id(ch)) {
                    self.record_error(LexicalError::InvalidIdentifierContinue, pos as u32);
                    return (TokenKind::Invalid, flags, parsed.end as u32);
                }
                pos = parsed.end;
            } else if b >= 0x80 {
                let Some(cp) = code_point_at(src, pos) else {
                    self.record_error(LexicalError::InvalidUtf8, pos as u32);
                    return (TokenKind::Invalid, flags, (pos + 1) as u32);
                };
                let Some(ch) = cp.value.to_char() else {
                    break;
                };
                if can_continue_id(ch) {
                    pos += cp.len as usize;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        if is_jsx {
            return (TokenKind::JsxIdent, flags, pos as u32);
        }

        let kind = if has_escape {
            let mut buf = [0u8; 32];
            let raw = unsafe { std::str::from_utf8_unchecked(&src[start..pos]) };
            if let Some(decoded) = decode_identifier_escapes(raw, &mut buf) {
                lookup_keyword_slice(decoded, IS_TS)
            } else {
                TokenKind::Ident
            }
        } else {
            TokenKind::Ident
        };

        (kind, flags, pos as u32)
    }

    #[cold]
    #[inline(never)]
    fn scan_private_ident(&mut self, flags: u8) -> (TokenKind, u8, u32) {
        let start = self.cursor as usize;
        if start + 1 >= self.source.len() {
            self.record_error(LexicalError::InvalidIdentifierStart, start as u32);
            return (TokenKind::Invalid, flags, (start + 1) as u32);
        }
        let next = self.source[start + 1];
        if (next.is_ascii_alphabetic() || next == b'_' || next == b'$')
            && let Some(end) = scan_ident_end_fast(self.source, start + 1)
        {
            return (TokenKind::PrivateIdent, flags, end);
        }
        self.cursor = (start + 1) as u32;
        let (k, f, end) = self.scan_slow_ident_or_keyword(flags, false);
        if k == TokenKind::Invalid {
            (TokenKind::Invalid, f, end)
        } else {
            (TokenKind::PrivateIdent, f, end)
        }
    }

    #[cold]
    #[inline(never)]
    fn scan_number(&mut self, mut flags: u8) -> (TokenKind, u8, u32) {
        let src = self.source;
        let start = self.cursor as usize;
        let mut pos = start;
        let kind = TokenKind::Number;

        if src[pos] == b'0' && pos + 1 < src.len() {
            match src[pos + 1] {
                b'x' | b'X' => {
                    pos += 2;
                    let Ok(next) = self.scan_radix_digits(pos, 16) else {
                        return (TokenKind::Invalid, flags, self.cursor);
                    };
                    return self.finish_number(next, TokenKind::HexInt, flags, true);
                }
                b'b' | b'B' => {
                    pos += 2;
                    let Ok(next) = self.scan_radix_digits(pos, 2) else {
                        return (TokenKind::Invalid, flags, self.cursor);
                    };
                    return self.finish_number(next, TokenKind::BinaryInt, flags, true);
                }
                b'o' | b'O' => {
                    pos += 2;
                    let Ok(next) = self.scan_radix_digits(pos, 8) else {
                        return (TokenKind::Invalid, flags, self.cursor);
                    };
                    return self.finish_number(next, TokenKind::OctalInt, flags, true);
                }
                b'0'..=b'9' => {
                    flags |= TokenFlags::LEGACY_OCTAL;
                    let mut is_octal = true;
                    pos += 1;
                    while pos < src.len() && src[pos].is_ascii_digit() {
                        if src[pos] >= b'8' {
                            is_octal = false;
                        }
                        pos += 1;
                    }
                    if pos < src.len() && src[pos] == b'_' {
                        self.record_error(LexicalError::NumericSeparatorMisuse, pos as u32);
                        return (TokenKind::Invalid, flags, (pos + 1) as u32);
                    }
                    if is_octal && !(pos < src.len() && matches!(src[pos], b'.' | b'e' | b'E')) {
                        return self.finish_number(pos, TokenKind::OctalInt, flags, false);
                    }
                }
                b'_' => {
                    self.last_error =
                        Some((LexicalError::NumericSeparatorMisuse, (pos + 1) as u32));
                    return (TokenKind::Invalid, flags, (pos + 2) as u32);
                }
                _ => {
                    pos += 1;
                }
            }
        } else if src[pos] != b'.' {
            let Ok(next) = self.scan_decimal_digits(pos) else {
                return (TokenKind::Invalid, flags, self.cursor);
            };
            pos = next;
        }

        let mut is_float = false;
        if pos < src.len() && src[pos] == b'.' {
            is_float = true;
            pos += 1;
            if pos < src.len() && src[pos] == b'_' {
                self.record_error(LexicalError::NumericSeparatorMisuse, pos as u32);
                return (TokenKind::Invalid, flags, (pos + 1) as u32);
            }
            if pos < src.len() && src[pos].is_ascii_digit() {
                let Ok(next) = self.scan_decimal_digits(pos) else {
                    return (TokenKind::Invalid, flags, self.cursor);
                };
                pos = next;
            }
        }

        if pos < src.len() && matches!(src[pos], b'e' | b'E') {
            is_float = true;
            pos += 1;
            if pos < src.len() && matches!(src[pos], b'+' | b'-') {
                pos += 1;
            }
            if pos >= src.len() || !src[pos].is_ascii_digit() {
                self.record_error(LexicalError::InvalidExponentPart, pos as u32);
                return (TokenKind::Invalid, flags, pos as u32);
            }
            let Ok(next) = self.scan_decimal_digits(pos) else {
                return (TokenKind::Invalid, flags, self.cursor);
            };
            pos = next;
        }

        self.finish_number(
            pos,
            kind,
            flags,
            !is_float && (flags & TokenFlags::LEGACY_OCTAL) == 0,
        )
    }

    fn finish_number(
        &mut self,
        mut pos: usize,
        mut kind: TokenKind,
        flags: u8,
        allow_bigint: bool,
    ) -> (TokenKind, u8, u32) {
        let src = self.source;
        if pos < src.len() && src[pos] == b'n' {
            if !allow_bigint {
                self.record_error(LexicalError::InvalidBigIntSuffix, pos as u32);
                return (TokenKind::Invalid, flags, (pos + 1) as u32);
            }
            pos += 1;
            kind = TokenKind::BigInt;
        }
        if pos < src.len() {
            let next = src[pos];
            if IDENT_CLASS[next as usize] != 0
                && (next < 0x80
                    || code_point_at(src, pos)
                        .and_then(|cp| cp.value.to_char())
                        .is_some_and(can_start_id))
            {
                self.record_error(LexicalError::IdentifierAfterNumericLiteral, pos as u32);
                return (TokenKind::Invalid, flags, pos as u32);
            }
        }
        (kind, flags, pos as u32)
    }

    fn scan_decimal_digits(&mut self, mut pos: usize) -> Result<usize, ()> {
        let src = self.source;
        let mut prev_sep = false;
        while pos < src.len() {
            let b = src[pos];
            if b.is_ascii_digit() {
                prev_sep = false;
                pos += 1;
            } else if b == b'_' {
                if prev_sep {
                    self.cursor = (pos + 1) as u32;
                    self.record_error(LexicalError::ConsecutiveNumericSeparators, pos as u32);
                    return Err(());
                }
                prev_sep = true;
                pos += 1;
            } else {
                break;
            }
        }
        if prev_sep {
            self.cursor = pos as u32;
            self.last_error = Some((LexicalError::NumericSeparatorMisuse, (pos - 1) as u32));
            return Err(());
        }
        Ok(pos)
    }

    fn scan_radix_digits(&mut self, mut pos: usize, radix: u8) -> Result<usize, ()> {
        let src = self.source;
        let start = pos;
        let mut prev_sep = false;
        while pos < src.len() {
            let b = src[pos];
            let valid = match radix {
                16 => b.is_ascii_hexdigit(),
                8 => (b'0'..=b'7').contains(&b),
                2 => b == b'0' || b == b'1',
                _ => false,
            };
            if valid {
                prev_sep = false;
                pos += 1;
            } else if b == b'_' {
                if pos == start {
                    self.cursor = (pos + 1) as u32;
                    self.record_error(LexicalError::NumericSeparatorMisuse, pos as u32);
                    return Err(());
                }
                if prev_sep {
                    self.cursor = (pos + 1) as u32;
                    self.record_error(LexicalError::ConsecutiveNumericSeparators, pos as u32);
                    return Err(());
                }
                prev_sep = true;
                pos += 1;
            } else {
                break;
            }
        }
        if pos == start {
            self.cursor = pos as u32;
            let err = match radix {
                16 => LexicalError::InvalidHexLiteral,
                8 => LexicalError::InvalidOctalLiteralDigit,
                _ => LexicalError::InvalidBinaryLiteral,
            };
            self.record_error(err, pos as u32);
            return Err(());
        }
        if prev_sep {
            self.cursor = pos as u32;
            self.last_error = Some((LexicalError::NumericSeparatorMisuse, (pos - 1) as u32));
            return Err(());
        }
        Ok(pos)
    }

    #[cold]
    #[inline(never)]
    fn scan_string_slow(&mut self, mut flags: u8) -> (TokenKind, u8, u32) {
        let src = self.source;
        let start = self.cursor as usize;
        let quote = src[start];
        let mut pos = start + 1;

        while pos < src.len() {
            let Some(off) = memchr4(quote, b'\\', b'\n', b'\r', &src[pos..]) else {
                self.last_error = Some((LexicalError::UnterminatedString, src.len() as u32));
                return (TokenKind::Invalid, flags, src.len() as u32);
            };
            pos += off;
            let b = src[pos];
            if b == quote {
                return (TokenKind::Str, flags, (pos + 1) as u32);
            }
            if b == b'\\' {
                match self.consume_escape(&mut pos, &mut flags, false) {
                    Ok(()) => {}
                    Err(err) => {
                        self.record_error(err, pos as u32);
                        return (TokenKind::Invalid, flags, pos as u32);
                    }
                }
            } else {
                self.record_error(LexicalError::UnterminatedString, pos as u32);
                return (TokenKind::Invalid, flags, pos as u32);
            }
        }

        self.record_error(LexicalError::UnterminatedString, pos as u32);
        (TokenKind::Invalid, flags, pos as u32)
    }

    #[cold]
    #[inline(never)]
    fn scan_template_start(&mut self, flags: u8) -> (TokenKind, u8, u32) {
        let start = self.cursor as usize;
        self.scan_template_segment(
            start + 1,
            flags,
            TokenKind::NoSubTemplate,
            TokenKind::TemplateHead,
        )
    }

    fn scan_template_segment(
        &mut self,
        mut pos: usize,
        mut flags: u8,
        tail_kind: TokenKind,
        mid_kind: TokenKind,
    ) -> (TokenKind, u8, u32) {
        let src = self.source;
        loop {
            let rest = &src[pos..];
            let special = memchr3(b'\\', b'`', b'$', rest);
            let plain_len = special.unwrap_or(rest.len());
            if (flags & TokenFlags::ESCAPED) == 0 && memchr(b'\r', &rest[..plain_len]).is_some() {
                flags |= TokenFlags::ESCAPED;
            }
            pos += plain_len;
            let Some(_) = special else {
                self.record_error(LexicalError::NonTerminatedTemplateLiteral, pos as u32);
                return (TokenKind::Invalid, flags, pos as u32);
            };
            match src[pos] {
                b'\\' => {
                    if self.consume_escape(&mut pos, &mut flags, true).is_err() {
                        flags |= TokenFlags::INVALID_ESCAPE;
                        if pos < src.len() {
                            pos += 1;
                        }
                    }
                }
                b'`' => {
                    return (tail_kind, flags, (pos + 1) as u32);
                }
                b'$' if src.get(pos + 1) == Some(&b'{') => {
                    return (mid_kind, flags, (pos + 2) as u32);
                }
                b'$' => {
                    pos += 1;
                }
                _ => unreachable!(),
            }
        }
    }

    fn consume_escape(
        &self,
        pos: &mut usize,
        flags: &mut u8,
        is_template: bool,
    ) -> Result<(), LexicalError> {
        let src = self.source;
        *pos += 1;
        *flags |= TokenFlags::ESCAPED;
        if *pos >= src.len() {
            return Err(LexicalError::UnterminatedString);
        }
        match src[*pos] {
            b'\\' | b'"' | b'\'' | b'n' | b'r' | b't' | b'b' | b'f' | b'v' => {
                *pos += 1;
                Ok(())
            }
            b'\n' => {
                *pos += 1;
                Ok(())
            }
            b'\r' => {
                *pos += 1;
                if *pos < src.len() && src[*pos] == b'\n' {
                    *pos += 1;
                }
                Ok(())
            }
            0xE2 if unicode_separator_len(src, *pos) > 0 => {
                *pos += 3;
                Ok(())
            }
            b'0' => {
                if src.get(*pos + 1).is_some_and(u8::is_ascii_digit) {
                    if is_template {
                        return Err(LexicalError::InvalidOctalEscape);
                    }
                    *flags |= TokenFlags::LEGACY_OCTAL;
                    let parsed = parse_octal(src, *pos);
                    *pos = parsed.end;
                    Ok(())
                } else {
                    *pos += 1;
                    Ok(())
                }
            }
            b'1'..=b'7' => {
                if is_template {
                    return Err(LexicalError::InvalidOctalEscape);
                }
                *flags |= TokenFlags::LEGACY_OCTAL;
                let parsed = parse_octal(src, *pos);
                *pos = parsed.end;
                Ok(())
            }
            b'8' | b'9' => {
                if is_template {
                    return Err(LexicalError::InvalidOctalEscape);
                }
                *flags |= TokenFlags::LEGACY_OCTAL;
                *pos += 1;
                Ok(())
            }
            b'x' => {
                let parsed = parse_hex2(src, *pos + 1).ok_or(LexicalError::InvalidHexEscape)?;
                *pos = parsed.end;
                Ok(())
            }
            b'u' => {
                let parsed = parse_unicode_escape(src, *pos + 1)
                    .ok_or(LexicalError::InvalidUnicodeEscape)?;
                *pos = parsed.end;
                let cp = parsed.value.to_u32();
                if (0xD800..=0xDFFF).contains(&cp) {
                    let paired = (0xD800..=0xDBFF).contains(&cp)
                        && src.get(*pos) == Some(&b'\\')
                        && src.get(*pos + 1) == Some(&b'u');
                    if paired {
                        let next = parse_unicode_escape(src, *pos + 2)
                            .ok_or(LexicalError::InvalidUnicodeEscape)?;
                        *pos = next.end;
                        if !(0xDC00..=0xDFFF).contains(&next.value.to_u32()) {
                            *flags |= TokenFlags::LONE_SURROGATES;
                        }
                    } else {
                        *flags |= TokenFlags::LONE_SURROGATES;
                    }
                }
                Ok(())
            }
            _ => {
                let cp = code_point_at(src, *pos).ok_or(LexicalError::InvalidUtf8)?;
                *pos += cp.len as usize;
                Ok(())
            }
        }
    }

    // =========================================================================
    // Context-Sensitive Rescanning (Regex, Template Tail, JSX)
    // =========================================================================

    pub fn rescan_regex(&mut self, start: u32) -> Result<RegexParts, (LexicalError, u32)> {
        let src = self.source;
        let mut pos = start as usize + 1;
        let mut in_class = false;

        while pos < src.len() {
            let b = src[pos];
            match b {
                b'\\' => {
                    pos += 1;
                    if pos >= src.len() {
                        return Err((LexicalError::UnterminatedRegexLiteral, pos as u32));
                    }
                    let esc = src[pos];
                    if esc == b'\n'
                        || esc == b'\r'
                        || (esc == 0xE2 && unicode_separator_len(src, pos) > 0)
                    {
                        return Err((LexicalError::InvalidRegexLineTerminator, pos as u32));
                    }
                    pos += 1;
                }
                b'[' => {
                    in_class = true;
                    pos += 1;
                }
                b']' => {
                    in_class = false;
                    pos += 1;
                }
                b'/' if !in_class => {
                    let pattern_end = pos as u32;
                    pos += 1;
                    let flags_start = pos as u32;
                    while pos < src.len() {
                        let fb = src[pos];
                        if is_ident_continue_ascii(fb) {
                            pos += 1;
                        } else if fb >= 0x80 {
                            if let Some(cp) = code_point_at(src, pos)
                                && cp.value.to_char().is_some_and(can_continue_id)
                            {
                                pos += cp.len as usize;
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    let end = pos as u32;
                    self.cursor = end;
                    self.prev_kind = TokenKind::Regex;
                    self.prev_end = end;
                    self.replace_last_collected_token(Token::new(TokenKind::Regex, start, end, 0));
                    return Ok(RegexParts {
                        span: Span::new(start, end),
                        pattern: Span::new(start + 1, pattern_end),
                        flags: Span::new(flags_start, end),
                    });
                }
                b'\n' | b'\r' => {
                    return Err((LexicalError::InvalidRegexLineTerminator, pos as u32));
                }
                0xE2 if unicode_separator_len(src, pos) > 0 => {
                    return Err((LexicalError::InvalidRegexLineTerminator, pos as u32));
                }
                _ => {
                    pos += 1;
                }
            }
        }

        Err((LexicalError::UnterminatedRegexLiteral, pos as u32))
    }

    pub fn rescan_template_tail(&mut self, rbrace_start: u32) -> Token {
        let (kind, flags, end) = self.scan_template_segment(
            rbrace_start as usize + 1,
            0,
            TokenKind::TemplateTail,
            TokenKind::TemplateMiddle,
        );
        self.cursor = end;
        self.prev_kind = kind;
        self.prev_end = end;
        let tok = Token::new(kind, rbrace_start, end, flags);
        self.replace_last_collected_token(tok);
        tok
    }

    #[inline(always)]
    pub fn next_jsx_tag_token(&mut self) -> Token {
        let mut tok = Token::eof(self.cursor);
        self.next_jsx_tag_token_into(&mut tok);
        tok
    }

    #[inline(always)]
    pub fn next_jsx_tag_token_into(&mut self, out: &mut Token) -> TokenKind {
        #[cfg(target_arch = "x86_64")]
        if self.has_avx2_bmi2() {
            return unsafe { self.next_jsx_tag_token_avx2_into(out) };
        }
        self.next_jsx_tag_token_fallback_into(out)
    }

    /// AVX2-accelerated JSX tag tokenizer (handles `' '`/`'\n'` arbitrary-length 32B indent,
    /// 32B JSX identifiers including hyphenated `data-foo`, and arbitrary-length 32B JSX
    /// attribute strings like Tailwind `className="..."` with ZERO fallback/memchr!).
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2", enable = "bmi1")]
    #[inline(never)]
    unsafe fn next_jsx_tag_token_avx2_into(&mut self, out: &mut Token) -> TokenKind {
        use std::arch::x86_64::*;
        let base = self.source.as_ptr();
        let src_len = self.source.len();
        let safe_end = self.safe_end;
        let mut pos = self.cursor as usize;
        if pos >= safe_end {
            return self.next_jsx_tag_token_fallback_into(out);
        }
        let mut byte = unsafe { *base.add(pos) };
        let mut flags = 0u8;
        if byte == b' ' {
            pos += 1;
            byte = unsafe { *base.add(pos) };
        } else if byte == b'\n' {
            flags = TokenFlags::LINE_BREAK_BEFORE;
            let v_sp = _mm256_set1_epi8(b' ' as i8);
            let v_tab = _mm256_set1_epi8(b'\t' as i8);
            loop {
                pos += 1;
                loop {
                    if pos >= safe_end {
                        return self.next_jsx_tag_token_fallback_into(out);
                    }
                    let non_ws = unsafe {
                        let chunk = _mm256_loadu_si256(base.add(pos).cast::<__m256i>());
                        let is_sp = _mm256_cmpeq_epi8(chunk, v_sp);
                        let is_tab = _mm256_cmpeq_epi8(chunk, v_tab);
                        !(_mm256_movemask_epi8(_mm256_or_si256(is_sp, is_tab)) as u32)
                    };
                    if non_ws != 0 {
                        pos += non_ws.trailing_zeros() as usize;
                        break;
                    }
                    pos += 32;
                }
                if pos >= safe_end {
                    return self.next_jsx_tag_token_fallback_into(out);
                }
                byte = unsafe { *base.add(pos) };
                if byte != b'\n' {
                    break;
                }
            }
        }

        if FAST_KIND.0[byte as usize] == TokenKind::Ident as u8 {
            let mask = unsafe { ident_stop_mask_32_avx2(base.add(pos + 1)) };
            if mask != 0 {
                let mut end = pos + 1 + mask.trailing_zeros() as usize;
                let mut stop = unsafe { *base.add(end) };
                if stop == b'-' {
                    while end < src_len {
                        let c = unsafe { *base.add(end) };
                        if IDENT_CLASS[c as usize] == 1 || c == b'-' {
                            end += 1;
                        } else {
                            stop = c;
                            break;
                        }
                    }
                }
                if !needs_slow_ident_scan(stop) {
                    let start = pos as u32;
                    let end32 = end as u32;
                    self.cursor = end32;
                    *out = Token::new(TokenKind::JsxIdent, start, end32, flags);
                    if C::COLLECT_TOKENS {
                        self.tokens.push(*out);
                    }
                    return TokenKind::JsxIdent;
                }
            }
            return self.next_jsx_tag_token_fallback_into(out);
        }

        let start = pos as u32;
        let (kind, end) = match byte {
            b'>' => (TokenKind::Gt, start + 1),
            b'=' => (TokenKind::Eq, start + 1),
            b'{' => (TokenKind::LBrace, start + 1),
            b'}' => (TokenKind::RBrace, start + 1),
            b'<' => (TokenKind::Lt, start + 1),
            b':' => (TokenKind::Colon, start + 1),
            b'.' => {
                if unsafe { *base.add(pos + 1) } == b'.' {
                    return self.next_jsx_tag_token_fallback_into(out);
                }
                (TokenKind::Dot, start + 1)
            }
            b'/' => {
                let b1 = unsafe { *base.add(pos + 1) };
                if b1 == b'/' || b1 == b'*' {
                    return self.next_jsx_tag_token_fallback_into(out);
                }
                (TokenKind::Slash, start + 1)
            }
            b'"' | b'\'' => {
                let mut p = pos + 1;
                if p + 32 <= src_len {
                    let v_q = _mm256_set1_epi8(byte as i8);
                    let decode_ent = self.decode_jsx_html_entities;
                    let v_amp = _mm256_set1_epi8(b'&' as i8);
                    while p + 32 <= src_len {
                        let mask = unsafe {
                            let chunk = _mm256_loadu_si256(base.add(p).cast::<__m256i>());
                            let m_q = _mm256_cmpeq_epi8(chunk, v_q);
                            let m_any = if decode_ent {
                                _mm256_or_si256(m_q, _mm256_cmpeq_epi8(chunk, v_amp))
                            } else {
                                m_q
                            };
                            _mm256_movemask_epi8(m_any) as u32
                        };
                        if mask != 0 {
                            let hit = p + mask.trailing_zeros() as usize;
                            if unsafe { *base.add(hit) } == byte {
                                let end32 = (hit + 1) as u32;
                                self.cursor = end32;
                                *out = Token::new(TokenKind::Str, start, end32, flags);
                                if C::COLLECT_TOKENS {
                                    self.tokens.push(*out);
                                }
                                return TokenKind::Str;
                            }
                            break;
                        }
                        p += 32;
                    }
                }
                return self.next_jsx_tag_token_fallback_into(out);
            }
            _ => return self.next_jsx_tag_token_fallback_into(out),
        };
        self.cursor = end;
        *out = Token::new(kind, start, end, flags);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    #[cold]
    #[inline(never)]
    fn next_jsx_tag_token_fallback_into(&mut self, out: &mut Token) -> TokenKind {
        let tok = self.next_jsx_tag_token_fallback();
        *out = tok;
        tok.kind
    }

    #[cold]
    #[inline(never)]
    fn next_jsx_tag_token_fallback(&mut self) -> Token {
        let src = self.source;
        let mut pos = self.cursor as usize;
        let mut line_break = false;

        loop {
            if pos >= src.len() {
                let mut tok = Token::eof(pos as u32);
                self.finish_eof_into(
                    &mut tok,
                    pos as u32,
                    if line_break {
                        TokenFlags::LINE_BREAK_BEFORE
                    } else {
                        0
                    },
                );
                return tok;
            }
            let b = src[pos];
            match b {
                b' ' | b'\t' | 0x0B | 0x0C => pos += 1,
                b'\n' => {
                    line_break = true;
                    pos = skip_lf_indent(src, pos + 1);
                }
                b'\r' => {
                    line_break = true;
                    pos += 1;
                    if pos < src.len() && src[pos] == b'\n' {
                        pos += 1;
                    }
                }
                b'/' if pos + 1 < src.len() && matches!(src[pos + 1], b'/' | b'*') => {
                    if !self.scan_comment_trivia(&mut pos, &mut line_break) {
                        let err_pos = self.cursor;
                        return self.push_token(Token::new(
                            TokenKind::Invalid,
                            err_pos,
                            err_pos,
                            0,
                        ));
                    }
                }
                _ if b >= 0x80 => {
                    if let Some((adv, is_lb)) = check_unicode_trivia(src, pos) {
                        pos += adv;
                        line_break |= is_lb;
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }

        let start = pos as u32;
        if self.pending_comment_start < self.comments.len() {
            self.attach_pending_comments(start);
        }
        let mut flags = if line_break {
            TokenFlags::LINE_BREAK_BEFORE
        } else {
            0
        };
        let b = src[pos];
        let (kind, end) = match b {
            b'>' => (TokenKind::Gt, start + 1),
            b'/' => (TokenKind::Slash, start + 1),
            b'{' => (TokenKind::LBrace, start + 1),
            b'}' => (TokenKind::RBrace, start + 1),
            b'<' => (TokenKind::Lt, start + 1),
            b'=' => (TokenKind::Eq, start + 1),
            b':' => (TokenKind::Colon, start + 1),
            b'.' => {
                if src.get(pos + 1) == Some(&b'.') && src.get(pos + 2) == Some(&b'.') {
                    (TokenKind::Spread, start + 3)
                } else {
                    (TokenKind::Dot, start + 1)
                }
            }
            b'"' | b'\'' => {
                let content = &src[pos + 1..];
                if self.decode_jsx_html_entities {
                    if let Some(off) = memchr2(b, b'&', content) {
                        if content[off] == b {
                            (TokenKind::Str, start + off as u32 + 2)
                        } else if let Some(end_off) = memchr(b, &content[off + 1..]) {
                            flags |= TokenFlags::ESCAPED;
                            (TokenKind::Str, start + off as u32 + 1 + end_off as u32 + 2)
                        } else {
                            self.last_error =
                                Some((LexicalError::UnterminatedString, src.len() as u32));
                            (TokenKind::Invalid, src.len() as u32)
                        }
                    } else {
                        self.last_error =
                            Some((LexicalError::UnterminatedString, src.len() as u32));
                        (TokenKind::Invalid, src.len() as u32)
                    }
                } else if let Some(off) = memchr(b, content) {
                    (TokenKind::Str, start + off as u32 + 2)
                } else {
                    self.last_error = Some((LexicalError::UnterminatedString, src.len() as u32));
                    (TokenKind::Invalid, src.len() as u32)
                }
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => {
                let mut p = start as usize + 1;
                let mut slow = false;
                while p < src.len() {
                    let c = src[p];
                    if IDENT_CLASS[c as usize] == 1 || c == b'-' {
                        p += 1;
                    } else if IDENT_CLASS[c as usize] == 0 {
                        break;
                    } else {
                        slow = true;
                        break;
                    }
                }
                if !slow {
                    (TokenKind::JsxIdent, p as u32)
                } else {
                    self.cursor = start;
                    let (k, f, e) = self.scan_slow_ident_or_keyword(flags, true);
                    flags = f;
                    (k, e)
                }
            }
            _ => {
                self.cursor = start;
                let (k, f, e) = self.scan_slow_ident_or_keyword(flags, true);
                flags = f;
                (k, e)
            }
        };

        self.cursor = end;
        self.prev_kind = kind;
        self.prev_end = end;
        self.push_token(Token::new(kind, start, end, flags))
    }

    #[inline(always)]
    pub fn next_jsx_child_token_into(&mut self, out: &mut Token) -> TokenKind {
        #[cfg(target_arch = "x86_64")]
        if self.has_avx2_bmi2() {
            return unsafe { self.next_jsx_child_token_avx2_into(out) };
        }
        self.next_jsx_child_token_fallback_into(out)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2", enable = "bmi1")]
    #[inline(never)]
    unsafe fn next_jsx_child_token_avx2_into(&mut self, out: &mut Token) -> TokenKind {
        use std::arch::x86_64::*;
        let src = self.source;
        let src_len = src.len();
        let from_pos = self.cursor;
        let start = from_pos as usize;
        if start >= src_len {
            self.finish_eof_into(out, from_pos, 0);
            return TokenKind::Eof;
        }
        let base = src.as_ptr();
        let first = unsafe { *base.add(start) };
        let (kind, end) = match first {
            b'<' => (TokenKind::Lt, from_pos + 1),
            b'{' => (TokenKind::LBrace, from_pos + 1),
            b'}' => (TokenKind::RBrace, from_pos + 1),
            b'>' => (TokenKind::Gt, from_pos + 1),
            _ => {
                let mut p = start + 1;
                let mut found: Option<u32> = None;
                if p + 32 <= src_len {
                    let v1 = _mm256_set1_epi8(b'<' as i8);
                    let v2 = _mm256_set1_epi8(b'{' as i8);
                    let v3 = _mm256_set1_epi8(b'}' as i8);
                    let v4 = _mm256_set1_epi8(b'>' as i8);
                    while p + 32 <= src_len {
                        let v = unsafe { _mm256_loadu_si256(base.add(p).cast::<__m256i>()) };
                        let m1 = _mm256_cmpeq_epi8(v, v1);
                        let m2 = _mm256_cmpeq_epi8(v, v2);
                        let m3 = _mm256_cmpeq_epi8(v, v3);
                        let m4 = _mm256_cmpeq_epi8(v, v4);
                        let any = _mm256_or_si256(_mm256_or_si256(m1, m2), _mm256_or_si256(m3, m4));
                        let mask = _mm256_movemask_epi8(any) as u32;
                        if mask != 0 {
                            found = Some((p + mask.trailing_zeros() as usize) as u32);
                            break;
                        }
                        p += 32;
                    }
                }
                let end = match found {
                    Some(e) => e,
                    None => match memchr4(b'<', b'{', b'}', b'>', &src[p..]) {
                        Some(off) => (p + off) as u32,
                        None => src_len as u32,
                    },
                };
                (TokenKind::JsxText, end)
            }
        };
        self.cursor = end;
        *out = Token::new(kind, from_pos, end, 0);
        if C::COLLECT_TOKENS {
            self.tokens.push(*out);
        }
        kind
    }

    #[cold]
    #[inline(never)]
    fn next_jsx_child_token_fallback_into(&mut self, out: &mut Token) -> TokenKind {
        let tok = self.next_jsx_child_token_fallback();
        *out = tok;
        tok.kind
    }

    #[cold]
    #[inline(never)]
    fn next_jsx_child_token_fallback(&mut self) -> Token {
        let src = self.source;
        let from_pos = self.cursor;
        let start = from_pos as usize;
        if start >= src.len() {
            let mut tok = Token::eof(from_pos);
            self.finish_eof_into(&mut tok, from_pos, 0);
            return tok;
        }
        let (kind, end) = match src[start] {
            b'<' => (TokenKind::Lt, from_pos + 1),
            b'{' => (TokenKind::LBrace, from_pos + 1),
            b'}' => (TokenKind::RBrace, from_pos + 1),
            b'>' => (TokenKind::Gt, from_pos + 1),
            _ => {
                let rest = &src[start..];
                let end = match memchr4(b'<', b'{', b'}', b'>', rest) {
                    Some(off) => from_pos + off as u32,
                    None => src.len() as u32,
                };
                (TokenKind::JsxText, end)
            }
        };
        self.cursor = end;
        self.prev_kind = kind;
        self.prev_end = end;
        self.push_token(Token::new(kind, from_pos, end, 0))
    }
}

#[inline(always)]
fn peek_byte(base: *const u8, len: usize, idx: usize) -> u8 {
    if idx < len {
        unsafe { *base.add(idx) }
    } else {
        0
    }
}

#[inline(always)]
fn skip_byte_run_simd(src: &[u8], mut pos: usize, target: u8) -> usize {
    let base = src.as_ptr();
    let len = src.len();
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::*;
        let needle = unsafe { _mm_set1_epi8(target as i8) };
        while pos + 16 <= len {
            let chunk = unsafe { _mm_loadu_si128(base.add(pos).cast::<__m128i>()) };
            let eq = unsafe { _mm_cmpeq_epi8(chunk, needle) };
            let non_match = (!unsafe { _mm_movemask_epi8(eq) }) & 0xFFFF;
            if non_match != 0 {
                return pos + non_match.trailing_zeros() as usize;
            }
            pos += 16;
        }
    }
    while pos < len && unsafe { *base.add(pos) } == target {
        pos += 1;
    }
    pos
}

#[inline(always)]
fn skip_spaces_swar(src: &[u8], pos: usize) -> usize {
    skip_byte_run_simd(src, pos, b' ')
}

#[inline(always)]
fn skip_lf_indent(src: &[u8], mut pos: usize) -> usize {
    let base = src.as_ptr();
    let len = src.len();
    loop {
        if pos >= len {
            return pos;
        }
        let b = unsafe { *base.add(pos) };
        if b == b' ' {
            pos = skip_byte_run_simd(src, pos, b' ');
        } else if b == b'\t' {
            pos = skip_byte_run_simd(src, pos, b'\t');
        } else if b == b'\n' {
            pos += 1;
        } else {
            return pos;
        }
    }
}

#[cold]
#[inline(never)]
fn check_unicode_trivia(src: &[u8], pos: usize) -> Option<(usize, bool)> {
    let sep = unicode_separator_len(src, pos);
    if sep > 0 {
        return Some((sep, true));
    }
    let cp = code_point_at(src, pos)?;
    if is_multi_byte_space(cp.value.to_u32()) {
        return Some((cp.len as usize, false));
    }
    None
}

#[inline]
fn contains_line_terminator(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        let Some(off) = memchr3(b'\n', b'\r', 0xE2, &bytes[i..]) else {
            return false;
        };
        i += off;
        if bytes[i] != 0xE2 || unicode_separator_len(bytes, i) > 0 {
            return true;
        }
        i += 1;
    }
    false
}

#[inline]
fn is_optimizer_annotation(src: &[u8], start: u32, end: u32) -> bool {
    let inner = &src[start as usize + 2..end as usize];
    let trimmed = inner.trim_ascii_start();
    matches!(trimmed.first(), Some(b'@' | b'#'))
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2", enable = "bmi1")]
#[inline]
unsafe fn scan_inline_block_comment_avx2(
    src: &[u8],
    body_start: usize,
    had_line_break: bool,
) -> Option<(usize, bool)> {
    use std::arch::x86_64::*;
    let base = src.as_ptr();
    let (mut slash_mask, lb_mask) = unsafe {
        let v = _mm256_loadu_si256(base.add(body_start + 1).cast::<__m256i>());
        let sm = _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, _mm256_set1_epi8(b'/' as i8))) as u32;
        let lm = if had_line_break {
            0u32
        } else {
            let m_lf = _mm256_cmpeq_epi8(v, _mm256_set1_epi8(b'\n' as i8));
            let m_cr = _mm256_cmpeq_epi8(v, _mm256_set1_epi8(b'\r' as i8));
            let m_e2 = _mm256_cmpeq_epi8(v, _mm256_set1_epi8(0xE2u8 as i8));
            _mm256_movemask_epi8(_mm256_or_si256(_mm256_or_si256(m_lf, m_cr), m_e2)) as u32
        };
        (sm, lm)
    };
    while slash_mask != 0 {
        let bit = slash_mask.trailing_zeros() as usize;
        let hit = body_start + 1 + bit;
        if unsafe { *base.add(hit - 1) } == b'*' {
            let mut has_lb = false;
            if !had_line_break {
                let first_b = unsafe { *base.add(body_start) };
                let before_mask = (1u32 << bit).wrapping_sub(1);
                if (first_b == b'\n'
                    || first_b == b'\r'
                    || first_b == 0xE2
                    || (lb_mask & before_mask) != 0)
                    && contains_line_terminator(&src[body_start..hit - 1])
                {
                    has_lb = true;
                }
            }
            return Some((hit + 1, has_lb));
        }
        slash_mask &= slash_mask - 1;
    }
    None
}
