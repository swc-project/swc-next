//! Scan raw spellings. Names become keywords only in the relevant production.

use memchr::{memchr, memchr2};
use swc_next_simd::{cmp::SimdPartialEq, memchr::memchr4, u8x16};

use crate::{ErrorKind, Event, EventKind, Owner, Span, SyntaxKind as K, recovery};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LexError {
    Number,
    String,
    LineBreakInString,
}

impl From<LexError> for ErrorKind {
    fn from(error: LexError) -> Self {
        match error {
            LexError::Number => Self::InvalidNumber,
            LexError::String | LexError::LineBreakInString => Self::InvalidString,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: K,
    pub span: Span,
    pub error: Option<LexError>,
    has_trivia: bool,
}

impl Token {
    pub(super) fn has_trivia_or_error(self) -> bool {
        self.has_trivia || self.kind == K::Error
    }

    pub(super) fn is_unknown_char(self) -> bool {
        self.kind == K::Error && self.error.is_none()
    }

    /// Delay comments and commas until the grammar has closed any preceding
    /// regions. Only a gap containing non-whitespace trivia needs a second pass.
    pub(super) fn trivia<E>(
        &mut self,
        bytes: &[u8],
        previous_end: u32,
        context: K,
        emit: &mut impl FnMut(Event) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.has_trivia {
            self.emit_trivia(bytes, previous_end, context, emit)?;
            self.has_trivia = false;
        }
        Ok(())
    }

    #[cold]
    fn emit_trivia<E>(
        &self,
        bytes: &[u8],
        previous_end: u32,
        context: K,
        emit: &mut impl FnMut(Event) -> Result<(), E>,
    ) -> Result<(), E> {
        // The lookahead already checked this gap. Search for markers and
        // skip whole comments so commas inside them stay part of the comment.
        let mut cursor = previous_end as usize;
        let limit = self.span.start as usize;
        while let Some(offset) = memchr2(b',', b'#', &bytes[cursor..limit]) {
            let start = cursor + offset;
            let (kind, end) = if bytes[start] == b'#' {
                (K::Comment, comment_end(bytes, start + 1))
            } else {
                (K::Comma, start + 1)
            };
            emit(Event {
                kind: EventKind::Token {
                    kind,
                    owner: Owner::new(context),
                },
                span: (start as u32..end as u32).into(),
            })?;
            cursor = end;
        }
        Ok(())
    }
}

fn skip_whitespace(bytes: &[u8], mut pos: usize) -> (usize, Option<&u8>) {
    loop {
        match bytes.get(pos) {
            Some(b' ' | b'\r' | b'\n' | b'\t') => pos += 1,
            Some(0xef) if bytes[pos..].starts_with(b"\xef\xbb\xbf") => pos += 3,
            other => return (pos, other),
        }
    }
}

#[inline]
fn comment_end(bytes: &[u8], pos: usize) -> usize {
    memchr2(b'\n', b'\r', &bytes[pos..]).map_or(bytes.len(), |offset| pos + offset)
}

/// Look through comments and commas without staging a list of trivia.
pub(super) fn significant(bytes: &[u8], pos: usize) -> usize {
    skip_trivia(bytes, pos).0
}

fn skip_trivia(bytes: &[u8], mut pos: usize) -> (usize, Option<&u8>) {
    loop {
        let (start, byte) = skip_whitespace(bytes, pos);
        pos = match byte {
            Some(b',') => start + 1,
            Some(b'#') => comment_end(bytes, start + 1),
            _ => return (start, byte),
        };
    }
}

// The lexer and delimiter lookahead both skip runs of GraphQL NameContinue.
const NAME_CONTINUE: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < table.len() {
        let byte = i as u8;
        table[i] = byte.is_ascii_alphanumeric() || byte == b'_';
        i += 1;
    }
    table
};

// Keep the block loop on the token path. Recovery lookahead shares the
// scalar scanner with the short tail.
#[inline]
fn scan_name(bytes: &[u8], pos: usize) -> usize {
    let mut rest = &bytes[pos..];
    // Check the bounds once per block and stop at the first non-name byte.
    while let Some((head, tail)) = rest.split_first_chunk::<8>() {
        for (offset, &byte) in head.iter().enumerate() {
            if !NAME_CONTINUE[usize::from(byte)] {
                return bytes.len() - rest.len() + offset;
            }
        }
        rest = tail;
    }
    name_end(bytes, bytes.len() - rest.len())
}

pub(super) fn name_end(bytes: &[u8], pos: usize) -> usize {
    let mut rest = &bytes[pos..];
    while let Some((&byte, tail)) = rest.split_first()
        && NAME_CONTINUE[usize::from(byte)]
    {
        rest = tail;
    }
    bytes.len() - rest.len()
}

pub(super) fn scan(source: &str, pos: u32) -> Token {
    let (start, byte) = skip_whitespace(source.as_bytes(), pos as usize);
    match byte {
        Some(b',' | b'#') => scan_after_trivia(source, start),
        _ => scan_token(source, start, byte, false),
    }
}

#[cold]
fn scan_after_trivia(source: &str, pos: usize) -> Token {
    let (start, byte) = skip_trivia(source.as_bytes(), pos);
    scan_token(source, start, byte, true)
}

#[inline(always)]
fn scan_token(source: &str, start: usize, byte: Option<&u8>, has_trivia: bool) -> Token {
    // Names and single-byte punctuation account for most significant tokens.
    const SIMPLE: [Option<K>; 256] = {
        let mut table = [None; 256];
        let mut i = 0;
        while i < table.len() {
            let byte = i as u8;
            table[i] = match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => Some(K::Ident),
                _ => K::punctuation_kind(byte),
            };
            i += 1;
        }
        table
    };

    let (kind, end) = match byte {
        None => (K::Eof, start),
        Some(&byte) => match SIMPLE[usize::from(byte)] {
            Some(K::Ident) => (K::Ident, scan_name(source.as_bytes(), start + 1)),
            Some(kind) => (kind, start + 1),
            None => return scan_other(source, start, byte, has_trivia),
        },
    };
    Token {
        kind,
        has_trivia,
        span: (start as u32..end as u32).into(),
        error: None,
    }
}

// Keep the calls for literals out of the common token scanner.
#[inline(never)]
fn scan_other(source: &str, start: usize, byte: u8, has_trivia: bool) -> Token {
    let bytes = source.as_bytes();
    let (kind, end, error) = match byte {
        b'"' => {
            let (end, error) = string(bytes, start);
            (K::String, end, error)
        }
        b'0'..=b'9' | b'-' => {
            let (end, kind, valid) = number(bytes, start);
            (kind, end, (!valid).then_some(LexError::Number))
        }
        b'.' if bytes[start..].starts_with(b"...") => (K::Spread, start + 3, None),
        _ => {
            let mut end = start + 1;
            while !source.is_char_boundary(end) {
                end += 1;
            }
            (K::Error, end, None)
        }
    };
    Token {
        kind: if error.is_some() { K::Error } else { kind },
        has_trivia,
        span: (start as u32..end as u32).into(),
        error,
    }
}

fn number(bytes: &[u8], start: usize) -> (usize, K, bool) {
    let mut pos = start + usize::from(bytes[start] == b'-');
    let integer = pos;
    while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
        pos += 1;
    }
    let mut valid = pos > integer && (pos == integer + 1 || bytes[integer] != b'0');
    let mut kind = K::Int;
    if bytes.get(pos) == Some(&b'.') {
        kind = K::Float;
        pos += 1;
        let fraction = pos;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        valid &= pos > fraction;
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        kind = K::Float;
        pos += 1;
        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
            pos += 1;
        }
        let exponent = pos;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        valid &= pos > exponent;
    }
    valid &= !matches!(
        bytes.get(pos),
        Some(b'.' | b'a'..=b'z' | b'A'..=b'Z' | b'_')
    );
    (pos, kind, valid)
}

// Check a short prefix inline. For longer runs, leave the rest of the
// search to memchr without rescanning the prefix.
fn find_quote(bytes: &[u8]) -> Option<usize> {
    let quote = u8x16::splat(b'"');
    let mut offset = 0;
    let (blocks, _) = bytes.as_chunks::<16>();
    for block in blocks.iter().take(4) {
        if let Some(lane) = u8x16::from_array(*block).simd_eq(quote).first_set() {
            return Some(offset + lane);
        }
        offset += 16;
    }
    memchr(b'"', &bytes[offset..]).map(|tail| offset + tail)
}

fn string(bytes: &[u8], start: usize) -> (usize, Option<LexError>) {
    if bytes[start..].starts_with(b"\"\"\"") {
        // Block strings only escape a triple quote. Backslashes elsewhere
        // cannot affect the position of the closing delimiter.
        let mut pos = start + 3;
        while let Some(offset) = find_quote(&bytes[pos..]) {
            pos += offset;
            if !bytes[pos + 1..].starts_with(b"\"\"") {
                pos += 1;
                continue;
            }
            if bytes[pos - 1] != b'\\' {
                return (pos + 3, None);
            }
            pos += 3;
        }
        return (
            unfinished_block_end(bytes, start + 3),
            Some(LexError::String),
        );
    }

    // Skip the ordinary prefix once. Subsequent escapes are often adjacent.
    let body = start + 1;
    let Some(offset) = memchr4(b'"', b'\\', b'\n', b'\r', &bytes[body..]) else {
        return (bytes.len(), Some(LexError::String));
    };
    let mut pos = body + offset;
    let mut valid = true;
    while let Some(byte) = bytes.get(pos) {
        match byte {
            b'"' => return (pos + 1, (!valid).then_some(LexError::String)),
            b'\n' | b'\r' => return (pos, Some(LexError::LineBreakInString)),
            b'\\' => {
                if let Some((_, end)) = escape(bytes, pos + 1) {
                    pos = end;
                } else {
                    valid = false;
                    pos += 1;
                }
            }
            _ => pos += 1,
        }
    }
    (pos, Some(LexError::String))
}

// Only an exhaustive search for the closing delimiter can disambiguate
// literal GraphQL examples in a description from a real following definition.
#[cold]
fn unfinished_block_end(bytes: &[u8], mut from: usize) -> usize {
    while let Some(n) = bytes[from..]
        .iter()
        .position(|b| matches!(b, b'\r' | b'\n'))
    {
        let end = from + n;
        from = significant(bytes, end);
        let word = (from as u32..name_end(bytes, from) as u32).into();
        if recovery::definition_header(bytes, word) {
            return end;
        }
    }
    bytes.len()
}

/// Decode one leading escape in a quoted GraphQL string, including its
/// backslash. Return the scalar and the remaining input, or `None` if the
/// input does not start with a valid escape. Block strings use different rules.
pub fn decode_escape(source: &str) -> Option<(char, &str)> {
    let rest = source.strip_prefix('\\')?;
    let (ch, end) = escape(rest.as_bytes(), 0)?;
    Some((ch, &rest[end..]))
}

fn escape(bytes: &[u8], pos: usize) -> Option<(char, usize)> {
    let ch = match *bytes.get(pos)? {
        b'u' => return unicode_escape(bytes, pos + 1),
        byte @ (b'"' | b'\\' | b'/') => char::from(byte),
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        _ => return None,
    };
    Some((ch, pos + 1))
}

fn unicode_escape(bytes: &[u8], pos: usize) -> Option<(char, usize)> {
    fn hex(bytes: &[u8]) -> Option<u32> {
        bytes.iter().try_fold(0, |value, &byte| {
            Some(value * 16 + char::from(byte).to_digit(16)?)
        })
    }

    if bytes.get(pos) == Some(&b'{') {
        // Leading zeros are unbounded, so check the value as we scan.
        let mut value = 0;
        for (len, &byte) in bytes[pos + 1..].iter().enumerate() {
            if byte == b'}' && len > 0 {
                return Some((char::from_u32(value)?, pos + len + 2));
            }
            value = value * 16 + char::from(byte).to_digit(16)?;
            if value > 0x10ffff {
                return None;
            }
        }
        return None;
    }
    let value = hex(bytes.get(pos..pos + 4)?)?;
    if (0xd800..=0xdbff).contains(&value) && bytes[pos + 4..].starts_with(b"\\u") {
        let tail = hex(bytes.get(pos + 6..pos + 10)?)?;
        if !(0xdc00..=0xdfff).contains(&tail) {
            return None;
        }
        let scalar = 0x10000 + ((value - 0xd800) << 10) + (tail - 0xdc00);
        return Some((char::from_u32(scalar)?, pos + 10));
    }
    Some((char::from_u32(value)?, pos + 4))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Delimiter {
    Open(u32),
    Close(u32, u8),
}

// Only comments and strings can hide a delimiter. Use their normal
// scanners even for malformed input. All delimiter bytes are ASCII.
pub(super) fn delimiters(bytes: &[u8], start: u32) -> impl Iterator<Item = Delimiter> {
    let mut pos = start as usize;
    std::iter::from_fn(move || {
        while let Some(&byte) = bytes.get(pos) {
            let at = pos;
            pos += 1;
            if NAME_CONTINUE[usize::from(byte)] {
                pos = name_end(bytes, pos);
                continue;
            }
            match byte {
                b'#' => pos = comment_end(bytes, pos),
                b'"' => pos = string(bytes, at).0,
                b'{' | b'[' | b'(' => return Some(Delimiter::Open(at as u32)),
                b'}' => return Some(Delimiter::Close(pos as u32, b'{')),
                b']' => return Some(Delimiter::Close(pos as u32, b'[')),
                b')' => return Some(Delimiter::Close(pos as u32, b'(')),
                _ => {}
            }
        }
        None
    })
}
