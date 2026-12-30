use crate::{
    ErrorKind as Error, KeyRole, KeyStyle, Response, ScalarKind, Sink, TokenKind as K, Version,
    parser::Parser, scalar,
};

fn bare(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
}

pub fn key_start(byte: u8) -> bool {
    bare(byte) || matches!(byte, b'\'' | b'"')
}

fn horizontal(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

fn bare_len(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|&&b| bare(b)).count()
}

// Look only at a possible key on the next physical line. The parser has not
// committed to a key yet, so neither escapes nor diagnostics are emitted here.
pub fn assignment_ahead(line: &str) -> bool {
    let line = line.strip_prefix("\r\n").unwrap_or(&line[1..]);
    let mut bytes = line.as_bytes();
    loop {
        bytes = &bytes[horizontal(bytes)..];
        match bytes.first() {
            Some(&quote @ (b'\'' | b'"')) => {
                bytes = &bytes[1..];
                loop {
                    match bytes.split_first() {
                        None | Some((b'\r' | b'\n', _)) => return false,
                        Some((&b, rest)) if b == quote => {
                            bytes = rest;
                            break;
                        }
                        Some((b'\\', [escaped, rest @ ..])) if quote == b'"' => {
                            if matches!(escaped, b'\r' | b'\n') {
                                return false;
                            }
                            bytes = rest;
                        }
                        Some((_, rest)) => bytes = rest,
                    }
                }
            }
            Some(&b) if bare(b) => bytes = &bytes[bare_len(bytes)..],
            _ => return false,
        }
        bytes = &bytes[horizontal(bytes)..];
        match bytes.first() {
            Some(b'=') => return true,
            Some(b'.') => bytes = &bytes[1..],
            _ => return false,
        }
    }
}

fn atom_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|b| {
            matches!(
                b,
                b' ' | b'\t'
                    | b'\r'
                    | b'\n'
                    | b'#'
                    | b'['
                    | b']'
                    | b'{'
                    | b'}'
                    | b','
                    | b'='
                    | b'"'
                    | b'\''
            )
        })
        .unwrap_or(bytes.len())
}

fn control(byte: u8) -> bool {
    byte == 0x7f || (byte < 0x20 && byte != b'\t')
}

impl<R: Response, T: Sink<R>> Parser<'_, T, R> {
    pub fn space(&mut self) -> Result<(), R::Break> {
        let len = horizontal(&self.source.as_bytes()[self.pos..]);
        if len == 0 {
            return Ok(());
        }
        self.take(K::Whitespace, len)
    }

    pub fn newline(&mut self) -> Result<(), R::Break> {
        let start = self.pos;
        self.line_ending()?;
        self.token(K::Newline, start)
    }

    fn line_ending(&mut self) -> Result<(), R::Break> {
        let start = self.pos;
        if self.peek() == Some(b'\r') {
            self.pos += 1;
            if self.peek() != Some(b'\n') {
                return self.error(Error::InvalidNewline, self.span(start));
            }
        }
        self.pos += 1;
        Ok(())
    }

    pub fn comment(&mut self) -> Result<(), R::Break> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b'\r' | b'\n') {
                break;
            }
            self.pos += 1;
            if control(b) {
                self.error(Error::ControlCharacter, self.span(self.pos - 1))?;
            }
        }
        self.token(K::Comment, start)
    }

    #[cold]
    pub fn unexpected(&mut self) -> Result<(), R::Break> {
        let start = self.pos;
        let kind = match self.peek().unwrap() {
            b']' => K::RBracket,
            b'}' => K::RBrace,
            b'{' => K::LBrace,
            b'=' => K::Equals,
            b',' => K::Comma,
            b'.' => K::Dot,
            _ => K::Invalid,
        };
        self.pos += self.source[start..].chars().next().unwrap().len_utf8();
        self.error(Error::Unexpected, self.span(start))?;
        self.token(kind, start)
    }

    pub fn key_segment(&mut self, role: KeyRole) -> Result<(), R::Break> {
        let start = self.pos;
        let style = match self.peek().unwrap() {
            quote @ (b'"' | b'\'') => {
                self.quoted(quote, false)?;
                if quote == b'"' {
                    KeyStyle::Basic
                } else {
                    KeyStyle::Literal
                }
            }
            _ => {
                self.pos += bare_len(&self.source.as_bytes()[start..]);
                KeyStyle::Bare
            }
        };
        self.token(K::Key { role, style }, start)
    }

    pub fn scalar(&mut self) -> Result<(), R::Break> {
        let start = self.pos;
        let bytes = self.source.as_bytes();
        self.pos += atom_len(&bytes[start..]);
        debug_assert!(self.pos > start);
        // Only a date followed by a time may contain an unquoted space.
        if self.pos - start == 10
            && scalar::date_prefix(&bytes[start..self.pos])
            && let [b' ', time @ ..] = &bytes[self.pos..]
            && scalar::time_prefix(time)
        {
            self.pos += 1 + atom_len(time);
        }
        let (kind, error) = scalar::classify(&bytes[start..self.pos], self.version);
        if let Some(error) = error {
            self.error(error, self.span(start))?;
        }
        self.token(kind, start)
    }

    pub fn string(&mut self) -> Result<(), R::Break> {
        let start = self.pos;
        let quote = self.peek().unwrap();
        let multiline = self.source.as_bytes()[start..].starts_with(&[quote; 3]);
        self.quoted(quote, multiline)?;
        let kind = match (quote == b'"', multiline) {
            (true, false) => ScalarKind::BasicString,
            (false, false) => ScalarKind::LiteralString,
            (true, true) => ScalarKind::MultilineBasicString,
            (false, true) => ScalarKind::MultilineLiteralString,
        };
        self.token(K::Scalar(kind), start)
    }

    fn quoted(&mut self, quote: u8, multiline: bool) -> Result<(), R::Break> {
        self.pos += if multiline { 3 } else { 1 };
        while let Some(b) = self.peek() {
            if b == quote {
                if !multiline {
                    self.pos += 1;
                    return Ok(());
                }
                // One or two quotes may precede the three closing ones.
                let quotes = self.source.as_bytes()[self.pos..]
                    .iter()
                    .take(5)
                    .take_while(|&&b| b == quote)
                    .count();
                self.pos += quotes;
                if quotes >= 3 {
                    return Ok(());
                }
            } else if b == b'\\' && quote == b'"' {
                self.escape(multiline)?;
            } else if matches!(b, b'\r' | b'\n') {
                if !multiline {
                    break;
                }
                self.line_ending()?;
            } else {
                self.pos += 1;
                if control(b) {
                    self.error(Error::ControlCharacter, self.span(self.pos - 1))?;
                }
            }
        }
        self.missing(Error::UnterminatedString)
    }

    fn escape(&mut self, multiline: bool) -> Result<(), R::Break> {
        let start = self.pos;
        self.pos += 1;
        let rest = &self.source.as_bytes()[self.pos..];
        let first = rest.first().copied();
        let valid = match first {
            Some(b'"' | b'\\' | b'b' | b'e' | b'f' | b'n' | b'r' | b't') => {
                self.pos += 1;
                true
            }
            Some(b @ (b'x' | b'u' | b'U')) => {
                let digits = match b {
                    b'x' => 2,
                    b'u' => 4,
                    _ => 8,
                };
                self.pos += 1;
                let mut value = 0;
                for &byte in rest[1..].iter().take(digits) {
                    let Some(digit) = (byte as char).to_digit(16) else {
                        break;
                    };
                    value = (value << 4) | digit;
                    self.pos += 1;
                }
                self.pos == start + 2 + digits && char::from_u32(value).is_some()
            }
            Some(b' ' | b'\t' | b'\n' | b'\r') if multiline => {
                let ws = horizontal(rest);
                let tail = &rest[ws..];
                if tail.starts_with(b"\r\n") {
                    self.pos += ws + 2;
                    true
                } else if tail.starts_with(b"\n") {
                    self.pos += ws + 1;
                    true
                } else {
                    self.pos += usize::from(ws > 0);
                    false
                }
            }
            None | Some(b'\n' | b'\r') => false,
            Some(_) => {
                self.pos += self.source[self.pos..].chars().next().unwrap().len_utf8();
                false
            }
        };
        let span = self.span(start);
        if !valid {
            self.error(Error::InvalidEscape, span)?;
        } else if self.version == Version::V1_0 && matches!(first, Some(b'e' | b'x')) {
            self.error(Error::UnsupportedEscape, span)?;
        }
        self.sink.escape(span, valid).into_result()
    }
}
