use memchr::memchr3;
use swc_next_simd::{
    cmp::{SimdPartialEq, SimdPartialOrd},
    memchr::AsciiByteSet,
    u8x16,
};

use crate::{
    ErrorKind as Error, KeyRole, KeyStyle, Response, ScalarKind, Sink, TokenKind as K, Version,
    parser::Parser, scalar,
};

const BARE_KEY: AsciiByteSet = AsciiByteSet::new(b"-_")
    .with_range(b'0', b'9')
    .with_range(b'A', b'Z')
    .with_range(b'a', b'z');
const ATOM_END: AsciiByteSet = AsciiByteSet::new(b" \t\r\n#[]{},=\"'");

// Tabs are allowed. CR and LF stop a run and are handled as line endings.
const CONTROL: AsciiByteSet = AsciiByteSet::new(b"\x7f")
    .with_range(0x00, 0x08)
    .with_range(0x0a, 0x1f);

pub fn key_start(byte: u8) -> bool {
    BARE_KEY.contains(byte) || matches!(byte, b'\'' | b'"')
}

fn horizontal(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

fn bare_len(bytes: &[u8]) -> usize {
    let (chunks, tail) = bytes.as_chunks::<8>();
    let mut len = 0;
    for chunk in chunks {
        for &b in chunk {
            if !BARE_KEY.contains(b) {
                return len;
            }
            len += 1;
        }
    }
    len + tail.iter().take_while(|&&b| BARE_KEY.contains(b)).count()
}

// Report the next quote, escape or control byte. A backslash is ordinary
// in a literal string, so use the quote for both delimiter comparisons.
#[inline]
fn string_boundary(bytes: &[u8], quote: u8) -> Option<(usize, u8)> {
    let escape = if quote == b'"' { b'\\' } else { quote };
    let special = |b: u8| b == quote || b == escape || b < 0x20 || b == 0x7f;

    // Short keys and adjacent escapes rarely need a full block.
    let mut pos = 0;
    for _ in 0..8 {
        let &b = bytes.get(pos)?;
        if special(b) {
            return Some((pos, b));
        }
        pos += 1;
    }
    while let Some(block) = bytes[pos..].first_chunk::<16>() {
        let chunk = u8x16::from_array(*block);
        let stop = chunk.simd_eq(u8x16::splat(quote))
            | chunk.simd_eq(u8x16::splat(escape))
            | chunk.simd_lt(u8x16::splat(0x20))
            | chunk.simd_eq(u8x16::splat(0x7f));
        if let Some(lane) = stop.first_set() {
            return Some((pos + lane, block[lane]));
        }
        pos += 16;
    }
    let tail = bytes[pos..].iter().position(|&b| special(b))?;
    Some((pos + tail, bytes[pos + tail]))
}

// Skip a possible quoted key without emitting escapes or diagnostics.
// Neither a key nor an escape inside it can cross a physical line.
fn after_quoted_key(mut bytes: &[u8], quote: u8) -> Option<&[u8]> {
    loop {
        let (offset, b) = string_boundary(bytes, quote)?;
        bytes = &bytes[offset + 1..];
        if b == quote {
            return Some(bytes);
        }
        let b = if b == b'\\' {
            let (&escaped, rest) = bytes.split_first()?;
            bytes = rest;
            escaped
        } else {
            b
        };
        if matches!(b, b'\r' | b'\n') {
            return None;
        }
    }
}

pub fn assignment_ahead(line: &str) -> bool {
    let line = line.strip_prefix("\r\n").unwrap_or(&line[1..]);
    let mut bytes = line.as_bytes();

    // Most array elements have no '=' on their line. Only inspect a
    // possible dotted key and its escapes when there is one.
    if memchr3(b'=', b'\n', b'\r', bytes).is_none_or(|i| bytes[i] != b'=') {
        return false;
    }

    loop {
        bytes = &bytes[horizontal(bytes)..];
        match bytes.first() {
            Some(&quote @ (b'\'' | b'"')) => {
                let Some(rest) = after_quoted_key(&bytes[1..], quote) else {
                    return false;
                };
                bytes = rest;
            }
            Some(&b) if BARE_KEY.contains(b) => bytes = &bytes[bare_len(bytes)..],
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
        .position(|&b| ATOM_END.contains(b))
        .unwrap_or(bytes.len())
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
        self.pos += 1;
        loop {
            let rest = &self.source.as_bytes()[self.pos..];
            self.pos += CONTROL.find(rest).unwrap_or(rest.len());
            if matches!(self.peek(), None | Some(b'\r' | b'\n')) {
                break;
            }
            self.pos += 1;
            self.error(Error::ControlCharacter, self.span(self.pos - 1))?;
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
        let bytes = self.source.as_bytes();
        while let Some((offset, b)) = string_boundary(&bytes[self.pos..], quote) {
            self.pos += offset;
            if b == quote {
                if !multiline {
                    self.pos += 1;
                    return Ok(());
                }
                // One or two quotes may precede the three closing ones.
                let quotes = bytes[self.pos..]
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
                    return self.missing(Error::UnterminatedString);
                }
                self.line_ending()?;
            } else {
                self.pos += 1;
                if CONTROL.contains(b) {
                    self.error(Error::ControlCharacter, self.span(self.pos - 1))?;
                }
            }
        }
        self.pos = bytes.len();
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
