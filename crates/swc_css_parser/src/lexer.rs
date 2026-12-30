//! CSS Syntax tokenization over the original UTF-8. Treat CRLF as one
//! newline and NUL as a replacement character without rewriting the input.

use swc_next_simd::memchr::AsciiByteSet;

use crate::{Dialect, TokenKind as K};

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: K,
    pub end: u32,
}

const fn newline(c: u8) -> bool {
    matches!(c, b'\r' | b'\n' | 12)
}

const fn space(c: u8) -> bool {
    matches!(c, b' ' | b'\t') || newline(c)
}

// Single-byte punctuation has a fixed token kind. The EOF sentinel
// identifies all other bytes when building BYTE_CLASS.
const PUNCTUATION: [K; 256] = {
    let mut table = [K::Eof; 256];
    let mut i = 0;
    while i < table.len() {
        table[i] = match i as u8 {
            b'{' => K::LBrace,
            b'}' => K::RBrace,
            b'[' => K::LBracket,
            b']' => K::RBracket,
            b'(' => K::LParen,
            b')' => K::RParen,
            b':' => K::Colon,
            b';' => K::Semicolon,
            b',' => K::Comma,
            c @ (b'&' | b'*' | b'>' | b'=' | b'~' | b'!' | b'|' | b'%') => K::Delim(c as char),
            _ => K::Eof,
        };
        i += 1;
    }
    table
};

// Share byte classes between token dispatch and name scans. A fieldless
// class avoids decoding a TokenKind tag for every leading byte.
#[derive(Clone, Copy, Eq, PartialEq)]
enum ByteClass {
    Punctuation,
    Space,
    NameStart,
    Digit,
    Dot,
    Other,
}

// Every non-ASCII byte continues a name. Escapes are handled separately.
const BYTE_CLASS: [ByteClass; 256] = {
    let mut table = [ByteClass::Other; 256];
    let mut i = 0;
    while i < table.len() {
        table[i] = match i as u8 {
            c if c.is_ascii_alphabetic() || c == b'_' || c >= 128 || c == 0 => ByteClass::NameStart,
            c if space(c) => ByteClass::Space,
            b'0'..=b'9' => ByteClass::Digit,
            b'.' => ByteClass::Dot,
            _ if !matches!(PUNCTUATION[i], K::Eof) => ByteClass::Punctuation,
            _ => ByteClass::Other,
        };
        i += 1;
    }
    table
};

const fn name_start(c: u8) -> bool {
    matches!(BYTE_CLASS[c as usize], ByteClass::NameStart)
}

const fn name_char(c: u8) -> bool {
    c == b'-'
        || matches!(
            BYTE_CLASS[c as usize],
            ByteClass::NameStart | ByteClass::Digit
        )
}

// Non-ASCII bytes and NUL continue a name. Only ASCII can end the run.
const NAME_END: AsciiByteSet = {
    let mut end = AsciiByteSet::new(b"");
    let mut byte = 0;
    while byte < 128 {
        if !name_char(byte) {
            end = end.with_range(byte, byte);
        }
        byte += 1;
    }
    end
};

fn valid_escape(bytes: &[u8]) -> bool {
    matches!(bytes, [b'\\', c, ..] if !newline(*c))
}

fn starts_ident(bytes: &[u8]) -> bool {
    match bytes {
        [b'-', rest @ ..] => {
            matches!(rest, [c, ..] if *c == b'-' || name_start(*c)) || valid_escape(rest)
        }
        [c, ..] => name_start(*c) || valid_escape(bytes),
        [] => false,
    }
}

fn starts_number(bytes: &[u8]) -> bool {
    let bytes = match bytes {
        [b'+' | b'-', rest @ ..] => rest,
        _ => bytes,
    };
    matches!(bytes, [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..])
}

fn after_space(bytes: &[u8], i: usize) -> usize {
    i + 1 + usize::from(bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n'))
}

/// Consume a valid escape, including the optional hex terminator.
fn escape(source: &str, slash: usize) -> (char, usize) {
    let bytes = source.as_bytes();
    let mut i = slash + 1;
    if !bytes[i].is_ascii_hexdigit() {
        let c = source[i..].chars().next().unwrap();
        return (c, i + c.len_utf8());
    }
    let mut value = 0;
    while i - slash <= 6
        && let Some(digit) = bytes.get(i).and_then(|&b| (b as char).to_digit(16))
    {
        value = value * 16 + digit;
        i += 1;
    }
    if bytes.get(i).is_some_and(|&c| space(c)) {
        i = after_space(bytes, i);
    }
    (
        char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER),
        i,
    )
}

// Compare a token's decoded name to a lowercase ASCII prefix. Return the
// end of the match in the original spelling, without allocating a string.
pub(super) fn ascii_prefix(name: &str, prefix: &[u8]) -> Option<usize> {
    let mut i = 0;
    for expected in prefix {
        let byte = *name.as_bytes().get(i)?;
        let c = if byte == b'\\' {
            let (c, end) = escape(name, i);
            i = end;
            c
        } else {
            i += 1;
            byte as char
        };
        if c.to_ascii_lowercase() != *expected as char {
            return None;
        }
    }
    Some(i)
}

#[inline]
pub(super) fn custom_name(name: &str) -> bool {
    match name.as_bytes() {
        [b'-', b'-', ..] => true,
        [b'\\', ..] | [b'-', b'\\', ..] => ascii_prefix(name, b"--").is_some(),
        _ => false,
    }
}

pub(super) struct Lexer<'a, const EXTENDED: bool, const POSTCSS: bool> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    pub dialect: Dialect,
    // Only strings and URLs can recurse while scanning a single token.
    interpolation_depth: u8,
    // In a Sass custom property only interpolation enters SassScript.
    pub raw_value: bool,
}

impl<'a, const EXTENDED: bool, const POSTCSS: bool> Lexer<'a, EXTENDED, POSTCSS> {
    pub fn new(source: &'a str, dialect: Dialect) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            pos: 0,
            dialect,
            interpolation_depth: 0,
            raw_value: false,
        }
    }

    pub fn first(&mut self) -> Token {
        if self.source.starts_with('\u{feff}') {
            self.pos = '\u{feff}'.len_utf8();
            return Token {
                kind: K::Bom,
                end: self.pos as u32,
            };
        }
        self.next()
    }

    pub fn at_colon(&self) -> bool {
        self.bytes.get(self.pos) == Some(&b':')
    }

    // Ordinary functions can be balanced without buffering their tokens.
    // Only accept an exposed terminator. Leave nested delimiters (including
    // semicolons in URLs), strings, comments and escapes to token lookahead.
    pub fn has_plain_terminator(&self) -> bool {
        const STOP: AsciiByteSet = AsciiByteSet::new(b";}{()[/\\\"'`");
        let mut rest = &self.bytes[self.pos..];
        let mut depth = 0usize;
        while let Some(i) = STOP.find(rest) {
            match rest[i] {
                b';' | b'}' => return depth == 0,
                b'(' if depth < crate::parser::MAX_DEPTH => depth += 1,
                b')' if depth != 0 => depth -= 1,
                _ => return false,
            }
            rest = &rest[i + 1..];
        }
        false
    }

    // Probe a Less selector or mixin head without advancing the lexer. Skip
    // flat groups only. Strings, comments, escapes, nested or mismatched
    // delimiters and long heads need the normal token lookahead.
    #[inline(never)]
    pub fn less_head_has_block(&self) -> Option<bool> {
        const GROUP_STOP: AsciiByteSet = AsciiByteSet::new(b"}{()[]/\\\"'`");
        const STOP: AsciiByteSet = GROUP_STOP.with_bytes(b";");
        let rest = &self.bytes[self.pos..];
        let mut rest = &rest[..rest.len().min(256)];
        while let Some(i) = STOP.find(rest) {
            let close = match rest[i] {
                b'{' if i > 0 && matches!(rest[i - 1], b'@' | b'$') => b'}',
                b'{' => return Some(true),
                b';' | b'}' => return Some(false),
                b'(' => b')',
                b'[' => b']',
                _ => return None,
            };
            // Semicolons inside a group can separate mixin arguments.
            rest = &rest[i + 1..];
            let end = GROUP_STOP.find(rest)?;
            if rest[end] != close {
                return None;
            }
            rest = &rest[end + 1..];
        }
        None
    }

    pub fn next(&mut self) -> Token {
        Token {
            kind: self.scan(),
            end: self.pos as u32,
        }
    }

    #[inline(always)]
    fn scan(&mut self) -> K {
        let start = self.pos;
        let Some(&first) = self.bytes.get(start) else {
            return K::Eof;
        };
        self.pos += 1;
        match BYTE_CLASS[usize::from(first)] {
            ByteClass::Punctuation => PUNCTUATION[usize::from(first)],
            ByteClass::NameStart => self.ident(start),
            ByteClass::Space => {
                self.skip_spaces();
                K::Whitespace
            }
            ByteClass::Digit => self.number(),
            ByteClass::Dot => {
                // A class selector is just a delimiter followed by a name.
                if !self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                    return K::Delim('.');
                }
                self.pos = start;
                self.number()
            }
            ByteClass::Other => self.scan_token(start, first),
        }
    }

    // Keep uncommon token forms out of the inlined punctuation, name
    // and whitespace dispatch.
    #[inline(never)]
    fn scan_token(&mut self, start: usize, first: u8) -> K {
        let rest = &self.bytes[start..];
        match first {
            b'-' if rest.starts_with(b"-->") => {
                self.pos += 2;
                K::Cdc
            }
            b'-' if starts_ident(rest) => self.ident_tail(start),
            b'+' | b'-' if starts_number(rest) => self.number(),
            b'\\' if valid_escape(rest) => {
                self.pos = start;
                self.ident_tail(start)
            }
            b'\\' => K::BadEscape,
            _ => self.scan_symbol(first),
        }
    }

    // Keep scans of strings, comments and prefixed names off the path
    // for ordinary identifiers beginning with a hyphen.
    #[inline(never)]
    fn scan_symbol(&mut self, first: u8) -> K {
        let rest = &self.bytes[self.pos..];
        match first {
            b'/' if self.eat(b'*') => self.block_comment(),
            b'/' if EXTENDED && !self.raw_value && self.eat(b'/') => {
                self.line_comment();
                K::LineComment
            }
            b'#' | b'@' | b'$' if EXTENDED && self.interpolation_start(first) => {
                self.pos += 1;
                K::InterpolationStart
            }
            b'$' if (EXTENDED || POSTCSS) && starts_ident(rest) => {
                self.name();
                K::Variable
            }
            b'\'' | b'"' => self.string(first),
            b'`' if EXTENDED && self.dialect == Dialect::Less => self.string(first),
            b'<' if rest.starts_with(b"!--") => {
                self.pos += 3;
                K::Cdo
            }
            b'@' if starts_ident(rest)
                || (EXTENDED
                    && self.dialect == Dialect::Less
                    && rest.first().is_some_and(|&c| name_char(c))) =>
            {
                self.name();
                K::AtKeyword
            }
            b'#' if rest.first().is_some_and(|&c| name_char(c)) || valid_escape(rest) => {
                self.name();
                K::Hash
            }
            _ => K::Delim(first as char),
        }
    }

    // Most identifiers end within one SIMD block. Inline just that block
    // in token dispatch and resume at the first escape or unscanned byte.
    #[inline(always)]
    fn ident(&mut self, start: usize) -> K {
        if let Some(block) = self.bytes[self.pos..].first_chunk::<16>() {
            if let Some(n) = NAME_END.find(block) {
                self.pos += n;
                return match block[n] {
                    b'(' => self.function(start),
                    b'\\' => self.ident_tail(start),
                    _ => K::Ident,
                };
            }
            self.pos += block.len();
        }
        self.ident_tail(start)
    }

    #[inline(never)]
    fn ident_tail(&mut self, start: usize) -> K {
        if self.name() != Some(b'(') {
            return K::Ident;
        }
        self.function(start)
    }

    #[inline(always)]
    fn function(&mut self, start: usize) -> K {
        // The first byte rules out most names without decoding escapes.
        self.pos += 1;
        if matches!(self.bytes[start], b'u' | b'U' | b'\\') {
            self.url_or_function(start)
        } else {
            K::Function
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.bytes.get(self.pos) != Some(&byte) {
            return false;
        }
        self.pos += 1;
        true
    }

    fn skip_spaces(&mut self) {
        while let Some(&c) = self.bytes.get(self.pos)
            && BYTE_CLASS[usize::from(c)] == ByteClass::Space
        {
            self.pos += 1;
        }
    }

    fn line_comment(&mut self) {
        self.pos += memchr::memchr3(b'\n', b'\r', 12, &self.bytes[self.pos..])
            .unwrap_or(self.bytes.len() - self.pos);
    }

    fn block_comment(&mut self) -> K {
        while let Some(n) = memchr::memchr(b'*', &self.bytes[self.pos..]) {
            self.pos += n + 1;
            if self.eat(b'/') {
                return K::Comment;
            }
        }
        self.pos = self.bytes.len();
        K::BadComment
    }

    // Leave the matching byte for the caller, advancing to EOF on a miss.
    #[inline]
    fn skip_until(&mut self, special: &AsciiByteSet) -> Option<u8> {
        let rest = &self.bytes[self.pos..];
        self.pos += special.find(rest).unwrap_or(rest.len());
        self.bytes.get(self.pos).copied()
    }

    // Return the terminator so an identifier can recognize a function
    // without reading the byte after the name a second time.
    #[inline]
    fn name(&mut self) -> Option<u8> {
        match self.skip_until(&NAME_END) {
            Some(b'\\') => self.escaped_name(),
            end => end,
        }
    }

    #[inline(never)]
    fn escaped_name(&mut self) -> Option<u8> {
        let mut pos = self.pos;
        // Escapes often occur in runs. Finish the name without starting a
        // new byte-set search after each escape.
        while let Some(&c) = self.bytes.get(pos) {
            if name_char(c) {
                pos += 1;
            } else if c == b'\\' && valid_escape(&self.bytes[pos..]) {
                pos = escape(self.source, pos).1;
            } else {
                self.pos = pos;
                return Some(c);
            }
        }
        self.pos = pos;
        None
    }

    // Dispatch consumes the optional sign or first digit, but a leading
    // decimal point must still be read by the fraction scanner.
    #[inline(never)]
    fn number(&mut self) -> K {
        fn skip_digits(mut bytes: &[u8]) -> &[u8] {
            while let [b'0'..=b'9', tail @ ..] = bytes {
                bytes = tail;
            }
            bytes
        }

        let mut rest = skip_digits(&self.bytes[self.pos..]);
        if let [b'.', b'0'..=b'9', tail @ ..] = rest {
            rest = skip_digits(tail);
        }
        if let [b'e' | b'E', exponent @ ..] = rest
            && let [b'+' | b'-', b'0'..=b'9', tail @ ..] | [b'0'..=b'9', tail @ ..] = exponent
        {
            rest = skip_digits(tail);
        }
        self.pos = self.bytes.len() - rest.len();
        if starts_ident(rest) {
            self.name();
            K::Dimension
        } else if rest.first() == Some(&b'%') {
            self.pos += 1;
            K::Percentage
        } else {
            K::Number
        }
    }

    // The marker was consumed by the caller. Interpolations in names are
    // parsed as regions, those inside strings and URLs stay part of the token.
    fn interpolation_start(&self, marker: u8) -> bool {
        self.bytes.get(self.pos) == Some(&b'{')
            && match self.dialect {
                Dialect::Scss => marker == b'#',
                Dialect::Less => matches!(marker, b'@' | b'$'),
                Dialect::Css | Dialect::PostCss => false,
            }
    }

    fn string(&mut self, quote: u8) -> K {
        // A byte in the unmarked run cannot end a string, start an
        // escape or begin a nested SCSS interpolation.
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"\\'\"\n\r\x0c#`");
        while let Some(c) = self.skip_until(&SPECIAL) {
            if c == quote {
                self.pos += 1;
                return K::String;
            }
            if newline(c) && (!EXTENDED || quote != b'`') {
                return K::BadString;
            }
            if c == b'\\'
                && let Some(&next) = self.bytes.get(self.pos + 1)
            {
                self.pos = if newline(next) {
                    after_space(self.bytes, self.pos + 1)
                } else {
                    escape(self.source, self.pos).1
                };
            } else {
                self.pos += 1;
                // Less substitutes names in strings, not nested expressions.
                // A literal "@{" need not have a matching brace.
                if EXTENDED
                    && self.dialect == Dialect::Scss
                    && self.interpolation_start(c)
                    && !self.interpolation()
                {
                    return K::BadString;
                }
            }
        }
        K::BadString
    }

    // Scan the expression with the normal token rules. In particular, braces
    // and double slashes inside an unquoted URL are part of the URL.
    fn interpolation(&mut self) -> bool {
        if usize::from(self.interpolation_depth) == crate::parser::MAX_DEPTH {
            return false;
        }
        self.pos += 1;
        self.interpolation_depth += 1;
        let raw = std::mem::replace(&mut self.raw_value, false);
        let mut braces = 1u32;
        let closed = loop {
            match self.scan() {
                K::LBrace | K::InterpolationStart => braces += 1,
                K::RBrace => {
                    braces -= 1;
                    if braces == 0 {
                        break true;
                    }
                }
                K::Eof | K::BadString | K::BadUrl | K::BadComment => break false,
                _ => {}
            }
        };
        self.raw_value = raw;
        self.interpolation_depth -= 1;
        closed
    }

    #[inline(never)]
    fn url_or_function(&mut self, name_start: usize) -> K {
        let name = &self.source[name_start..self.pos - 1];
        if ascii_prefix(name, b"url") != Some(name.len()) {
            return K::Function;
        }
        let start = self.pos;
        self.skip_spaces();
        // Less allows an escaped quoted string as a URL argument. Expose
        // the escape and string as components, leaving ~/paths opaque.
        if EXTENDED && self.dialect == Dialect::Less && self.eat(b'~') {
            self.skip_spaces();
            if !matches!(self.bytes.get(self.pos), Some(b'\'' | b'"')) {
                return self.preprocessor_url();
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'\'' | b'"')) {
            self.pos = start;
            return K::Function;
        }
        if EXTENDED && self.dialect == Dialect::Scss && self.bytes.get(self.pos) == Some(&b'$') {
            self.pos += 1;
            self.name();
            self.skip_spaces();
            if self.bytes.get(self.pos) == Some(&b'+') {
                self.pos = start;
                return K::Function;
            }
        }
        // Plugins can compute an unquoted URL with a function. Only a
        // function in the first position opens a component list. Data URLs
        // must remain a single token even if their payload contains '('.
        if (POSTCSS || EXTENDED) && starts_ident(&self.bytes[self.pos..]) {
            self.name();
            if self.bytes.get(self.pos) == Some(&b'(') {
                self.pos = start;
                return K::Function;
            }
        }
        if EXTENDED {
            return self.preprocessor_url();
        }
        // Unquoted data URLs may contain semicolons, braces and comment-like
        // sequences. Even a bad URL consumes through the next unescaped ')'.
        // The range includes whitespace and non-printable controls. CSS
        // treats NUL as a replacement character, so it stays in the run.
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"()'\"\\\x7f").with_range(1, b' ');
        let mut bad = false;
        while let Some(c) = self.skip_until(&SPECIAL) {
            if c == b')' {
                self.pos += 1;
                return if bad { K::BadUrl } else { K::Url };
            }
            if space(c) {
                let after_comma = POSTCSS && self.bytes[self.pos - 1] == b',';
                self.skip_spaces();
                bad |= !after_comma && self.bytes.get(self.pos) != Some(&b')');
            } else if valid_escape(&self.bytes[self.pos..]) {
                self.pos = escape(self.source, self.pos).1;
            } else {
                bad = true;
                self.pos += 1;
            }
        }
        K::BadUrl
    }

    // In particular, never start a line comment in a protocol-relative URL.
    // A preprocessor may also compute a URL with a nested function call.
    fn preprocessor_url(&mut self) -> K {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"()'\"\\#@$");
        let mut depth = 1;
        while let Some(c) = self.skip_until(&SPECIAL) {
            self.pos += 1;
            match c {
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return K::Url;
                    }
                }
                b'(' => depth += 1,
                b'\\' if self.pos < self.bytes.len() => {
                    self.pos = escape(self.source, self.pos - 1).1
                }
                b'\'' | b'"' if self.string(c) != K::String => return K::BadUrl,
                _ if self.interpolation_start(c) && !self.interpolation() => return K::BadUrl,
                _ => {}
            }
        }
        K::BadUrl
    }
}
