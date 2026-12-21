//! CSS Syntax tokenization over the original UTF-8. Treat CRLF as one
//! newline and NUL as a replacement character without rewriting the input.

use crate::{Dialect, Span, TokenKind as K};

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: K,
    pub span: Span,
}

const fn newline(c: u8) -> bool {
    matches!(c, b'\r' | b'\n' | 12)
}

const fn space(c: u8) -> bool {
    matches!(c, b' ' | b'\t') || newline(c)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum NameByte {
    Other,
    Space,
    Continue,
    Start,
}

// Every byte of a non-ASCII code point continues a name. Escapes are handled separately.
const NAME: [NameByte; 256] = {
    let mut table = [NameByte::Other; 256];
    let mut i = 0;
    while i < table.len() {
        let byte = i as u8;
        if byte.is_ascii_alphabetic() || byte == b'_' || byte >= 128 || byte == 0 {
            table[i] = NameByte::Start;
        } else if byte.is_ascii_digit() || byte == b'-' {
            table[i] = NameByte::Continue;
        } else if space(byte) {
            table[i] = NameByte::Space;
        }
        i += 1;
    }
    table
};

const fn name_start(c: u8) -> bool {
    matches!(NAME[c as usize], NameByte::Start)
}

fn name_char(c: u8) -> bool {
    matches!(NAME[usize::from(c)], NameByte::Start | NameByte::Continue)
}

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
                span: (0..self.pos as u32).into(),
            };
        }
        self.next()
    }

    pub fn next(&mut self) -> Token {
        let start = self.pos;
        let kind = self.scan();
        Token {
            kind,
            span: (start as u32..self.pos as u32).into(),
        }
    }

    #[inline(always)]
    fn scan(&mut self) -> K {
        let start = self.pos;
        let rest = &self.bytes[start..];
        let Some(&first) = rest.first() else {
            return K::Eof;
        };
        self.pos += 1;
        // The end of input was handled above. Use its tag for bytes that
        // need a full token scan, keeping punctuation on one dispatch path.
        const DISPATCH: [K; 256] = {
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
                    c @ (b'&' | b'*' | b'>' | b'=' | b'~' | b'!' | b'|' | b'%') => {
                        K::Delim(c as char)
                    }
                    c if space(c) => K::Whitespace,
                    c if name_start(c) => K::Ident,
                    b'0'..=b'9' | b'.' => K::Number,
                    _ => K::Eof,
                };
                i += 1;
            }
            table
        };
        match DISPATCH[first as usize] {
            K::Eof => self.scan_token(start, first),
            K::Ident => self.ident(start),
            K::Number => {
                // A class selector is just a delimiter followed by a name.
                if first == b'.' {
                    if !rest.get(1).is_some_and(u8::is_ascii_digit) {
                        return K::Delim('.');
                    }
                    self.pos = start;
                }
                self.number()
            }
            K::Whitespace => {
                self.skip_spaces();
                K::Whitespace
            }
            kind => kind,
        }
    }

    // Avoid duplicating names, strings and numeric scanning at each
    // punctuation and trivia dispatch in the parser.
    #[inline(never)]
    fn scan_token(&mut self, start: usize, first: u8) -> K {
        let rest = &self.bytes[start..];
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
            b'$' if (EXTENDED || POSTCSS) && starts_ident(&rest[1..]) => {
                self.name();
                K::Variable
            }
            b'\'' | b'"' => self.string(first),
            b'`' if EXTENDED && self.dialect == Dialect::Less => self.string(first),
            b'<' if rest.starts_with(b"<!--") => {
                self.pos += 3;
                K::Cdo
            }
            b'-' if rest.starts_with(b"-->") => {
                self.pos += 2;
                K::Cdc
            }
            b'@' if starts_ident(&rest[1..])
                || (EXTENDED
                    && self.dialect == Dialect::Less
                    && rest.get(1).is_some_and(|&c| name_char(c))) =>
            {
                self.name();
                K::AtKeyword
            }
            b'#' if rest.get(1).is_some_and(|&c| name_char(c)) || valid_escape(&rest[1..]) => {
                self.name();
                K::Hash
            }
            b'+' | b'-' if starts_number(rest) => self.number(),
            b'-' | b'\\' if starts_ident(rest) => {
                // The first name byte is already consumed unless it opens an escape.
                if first == b'\\' {
                    self.pos = start;
                }
                self.ident(start)
            }
            b'\\' => K::BadEscape,
            _ => K::Delim(first as char),
        }
    }

    #[inline(never)]
    fn ident(&mut self, start: usize) -> K {
        if self.name() != Some(b'(') {
            return K::Ident;
        }
        // Only a possible escaped URL name needs a UTF-8 slice and decoding.
        let name = &self.bytes[start..self.pos];
        self.pos += 1;
        if name.eq_ignore_ascii_case(b"url")
            || name.len() > 3
                && matches!(name[0], b'u' | b'U' | b'\\')
                && ascii_prefix(&self.source[start..self.pos - 1], b"url") == Some(name.len())
        {
            return self.url();
        }
        K::Function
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
            && NAME[usize::from(c)] == NameByte::Space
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

    // Return the terminator so an identifier can recognize a function
    // without reading the byte after the name a second time.
    #[inline]
    fn name(&mut self) -> Option<u8> {
        let mut pos = self.pos;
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

    fn digits(&mut self) {
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
            self.pos += 1;
        }
    }

    // Dispatch consumes the optional sign or first digit, but a leading
    // decimal point must still be read by the fraction scanner.
    #[inline(never)]
    fn number(&mut self) -> K {
        self.digits();
        if matches!(self.bytes[self.pos..], [b'.', b'0'..=b'9', ..]) {
            self.pos += 1;
            self.digits();
        }
        let exponent = match &self.bytes[self.pos..] {
            [b'e' | b'E', b'+' | b'-', b'0'..=b'9', ..] => 2,
            [b'e' | b'E', b'0'..=b'9', ..] => 1,
            _ => 0,
        };
        if exponent != 0 {
            self.pos += exponent;
            self.digits();
        }
        if starts_ident(&self.bytes[self.pos..]) {
            self.name();
            K::Dimension
        } else if self.eat(b'%') {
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
        const SPECIAL: [bool; 256] = {
            let mut table = [false; 256];
            let mut i = 0;
            while i < 256 {
                table[i] = matches!(
                    i as u8,
                    b'\\' | b'\'' | b'"' | b'\n' | b'\r' | 12 | b'#' | b'`'
                );
                i += 1;
            }
            table
        };
        loop {
            let mut pos = self.pos;
            while self.bytes.get(pos).is_some_and(|&c| !SPECIAL[c as usize]) {
                pos += 1;
            }
            self.pos = pos;
            let Some(&c) = self.bytes.get(pos) else {
                break;
            };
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

    fn url(&mut self) -> K {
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
        let mut bad = false;
        while let Some(&c) = self.bytes.get(self.pos) {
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
                bad |= matches!(c, b'\'' | b'"' | b'(' | b'\\' | 1..=8 | 11 | 14..=31 | 127);
                self.pos += 1;
            }
        }
        K::BadUrl
    }

    // In particular, never start a line comment in a protocol-relative URL.
    // A preprocessor may also compute a URL with a nested function call.
    fn preprocessor_url(&mut self) -> K {
        let mut depth = 1;
        while let Some(&c) = self.bytes.get(self.pos) {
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
