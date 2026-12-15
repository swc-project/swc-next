use swc_next_simd::{
    cmp::{SimdPartialEq, SimdPartialOrd},
    mask8x16, u8x16,
};

use crate::{Error, ErrorKind, Event, EventKind, Sink, Span, parser::Parser};

impl<S: Sink> Parser<'_, '_, S> {
    pub(super) fn span_from(&self, start: usize) -> Span {
        // parse_with checks the source length before scanning starts.
        (start as u32..self.pos as u32).into()
    }

    #[inline(always)]
    pub fn scan(&mut self) -> Result<Option<Event>, Error> {
        use EventKind::*;

        let bytes = self.source.as_bytes();
        self.pos = skip_whitespace(bytes, self.pos);
        let start = self.pos;
        let Some(&byte) = bytes.get(start) else {
            return Ok(None);
        };
        self.pos += 1;
        let kind = match byte {
            b'{' => ObjectStart,
            b'}' => ObjectEnd,
            b'[' => ArrayStart,
            b']' => ArrayEnd,
            b':' => Colon,
            b',' => Comma,
            b'"' => {
                self.string(start)?;
                String
            }
            b'-' | b'0'..=b'9' => {
                let (kind, valid) = number(bytes, start, &mut self.pos);
                if !valid {
                    self.error(ErrorKind::InvalidNumber, self.span_from(start))?;
                }
                kind
            }
            b't' if bytes[self.pos..].starts_with(b"rue") => {
                self.pos += 3;
                True
            }
            b'f' if bytes[self.pos..].starts_with(b"alse") => {
                self.pos += 4;
                False
            }
            b'n' if bytes[self.pos..].starts_with(b"ull") => {
                self.pos += 3;
                Null
            }
            b'/' if bytes.get(self.pos) == Some(&b'/') => {
                self.pos += 1;
                self.pos += self.source[self.pos..]
                    .find(['\r', '\n'])
                    .unwrap_or(bytes.len() - self.pos);
                LineComment
            }
            b'/' if bytes.get(self.pos) == Some(&b'*') => {
                self.pos += 1;
                if let Some(len) = self.source[self.pos..].find("*/") {
                    self.pos += len + 2;
                } else {
                    self.pos = bytes.len();
                    self.error(ErrorKind::UnterminatedComment, self.span_from(start))?;
                }
                BlockComment
            }
            _ => {
                self.pos = skip_invalid_word(bytes, self.pos);
                self.error(ErrorKind::UnexpectedToken, self.span_from(start))?;
                Invalid
            }
        };
        Ok(Some(Event {
            kind,
            span: self.span_from(start),
        }))
    }

    #[inline]
    fn string(&mut self, start: usize) -> Result<(), Error> {
        let bytes = self.source.as_bytes();
        loop {
            self.pos += string_run(&bytes[self.pos..]);
            // Adjacent escapes and the closing quote need no further scan.
            while bytes.get(self.pos) == Some(&b'\\') {
                self.escape()?;
            }
            match bytes.get(self.pos) {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(());
                }
                // Resume at the next line so one unfinished string does not
                // consume the rest of a file being edited.
                None | Some(b'\r' | b'\n') => {
                    return self.error(ErrorKind::UnterminatedString, self.span_from(start));
                }
                Some(0x20..) => continue,
                Some(_) => {
                    let start = self.pos;
                    self.pos += 1;
                    self.error(ErrorKind::ControlCharacter, self.span_from(start))?;
                }
            }
        }
    }

    fn escape(&mut self) -> Result<(), Error> {
        let start = self.pos;
        self.pos += 1;
        let bytes = self.source.as_bytes();
        let valid = match bytes.get(self.pos) {
            Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                self.pos += 1;
                true
            }
            Some(b'u') => {
                self.pos += 1;
                let digits = &bytes[self.pos..];
                // Check all four bytes together, with no branch per digit.
                if let Some(hex) = digits.first_chunk::<4>()
                    && hex
                        .iter()
                        .fold(true, |valid, b| valid & b.is_ascii_hexdigit())
                {
                    self.pos += 4;
                    true
                } else {
                    // Leave the first non-hex byte for normal string recovery.
                    self.pos += digits.iter().take_while(|b| b.is_ascii_hexdigit()).count();
                    false
                }
            }
            None | Some(b'\r' | b'\n') => false,
            Some(_) => {
                self.pos += self.source[self.pos..].chars().next().unwrap().len_utf8();
                false
            }
        };
        let span = self.span_from(start);
        if !valid {
            self.error(ErrorKind::InvalidEscape, span)?;
        }
        self.sink.escape(span, valid);
        Ok(())
    }
}

#[cold]
fn skip_invalid_word(bytes: &[u8], mut pos: usize) -> usize {
    // Skip the whole invalid word, stopping at a possible synchronization point.
    while let Some(&next) = bytes.get(pos) {
        if matches!(
            next,
            b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'/' | b',' | b':' | b'{' | b'}' | b'[' | b']'
        ) {
            break;
        }
        pos += 1;
    }
    pos
}

#[inline(always)]
fn skip_whitespace(bytes: &[u8], mut pos: usize) -> usize {
    let Some(&first) = bytes.get(pos) else {
        return pos;
    };
    if first > b' ' {
        return pos;
    }

    // Keep LF on the direct path. After CR, look for the LF of a CRLF
    // before checking the indentation.
    if first != b'\n' {
        if first == b'\r' {
            pos += 1;
        }
        if bytes.get(pos) != Some(&b'\n') {
            return skip_whitespace_tail(bytes, pos);
        }
    }
    pos += 1;

    // Check the byte after a common indent in the same bounds check.
    if let Some(head) = bytes[pos..].first_chunk::<5>() {
        let len = if head[..4] == [b' '; 4] {
            if head[4] > b' ' {
                return pos + 4;
            }
            if head[4] == b' ' {
                return skip_spaces(bytes, pos + 5);
            }
            4
        } else if head[..4] == [b'\t'; 4] {
            4
        } else if head[..2] == [b' '; 2] || head[..2] == [b'\t'; 2] {
            2
        } else {
            usize::from(matches!(head[0], b' ' | b'\t'))
        };
        pos += len;
        if head[len] > b' ' {
            return pos;
        }
    }

    while let Some(block) = bytes[pos..].first_chunk::<16>() {
        let chunk = u8x16::from_array(*block);
        let whitespace = chunk.simd_eq(u8x16::splat(b' '))
            | chunk.simd_eq(u8x16::splat(b'\t'))
            | chunk.simd_eq(u8x16::splat(b'\n'))
            | chunk.simd_eq(u8x16::splat(b'\r'));
        if let Some(index) = (!whitespace).first_set() {
            return pos + index;
        }
        pos += 16;
    }

    skip_whitespace_tail(bytes, pos)
}

#[inline]
fn skip_spaces(bytes: &[u8], mut pos: usize) -> usize {
    // The first five spaces are known. Advance a word at a time without
    // rereading its first byte on the preceding iteration.
    let mut rest = &bytes[pos..];
    while let Some((word, next)) = rest.split_first_chunk::<8>() {
        let diff = u64::from_le_bytes(*word) ^ u64::from_le_bytes([b' '; 8]);
        if diff != 0 {
            // In little-endian order each matching byte adds eight zero bits.
            pos += (diff.trailing_zeros() / 8) as usize;
            break;
        }
        rest = next;
        pos += 8;
    }
    skip_whitespace_tail(bytes, pos)
}

#[inline]
fn skip_whitespace_tail(bytes: &[u8], mut pos: usize) -> usize {
    while matches!(bytes.get(pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        pos += 1;
    }
    pos
}

#[inline]
fn string_mask(block: &[u8; 16]) -> mask8x16 {
    let chunk = u8x16::from_array(*block);
    chunk.simd_eq(u8x16::splat(b'"'))
        | chunk.simd_eq(u8x16::splat(b'\\'))
        | chunk.simd_lt(u8x16::splat(0x20))
}

/// Scan ordinary string bytes, checking control characters in the same pass.
#[inline]
fn string_run(bytes: &[u8]) -> usize {
    let Some(first) = bytes.first_chunk::<16>() else {
        return bytes
            .iter()
            .position(|&b| b < 0x20 || matches!(b, b'"' | b'\\'))
            .unwrap_or(bytes.len());
    };
    // A single probe covers most keys. Keep the wider loop out of this path.
    if let Some(index) = string_mask(first).first_set() {
        return index;
    }
    long_string_run(bytes)
}

/// The first 16 bytes are clean. Test two vectors at a time and only locate
/// the exact byte in the first pair with a hit.
fn long_string_run(bytes: &[u8]) -> usize {
    let mut pos = 16;
    while let Some(pair) = bytes[pos..].first_chunk::<32>() {
        let blocks = pair.as_chunks::<16>().0;
        if (string_mask(&blocks[0]) | string_mask(&blocks[1])).any() {
            break;
        }
        pos += 32;
    }
    while let Some(block) = bytes[pos..].first_chunk::<16>() {
        if let Some(index) = string_mask(block).first_set() {
            return pos + index;
        }
        pos += 16;
    }
    // Overlap the last clean block, so no load extends beyond the input.
    if pos < bytes.len() {
        let last = bytes.last_chunk::<16>().unwrap();
        return bytes.len() - 16 + string_mask(last).first_set().unwrap_or(16);
    }
    pos
}

fn digits(bytes: &[u8], pos: &mut usize) -> bool {
    let start = *pos;
    while bytes.get(*pos).is_some_and(u8::is_ascii_digit) {
        *pos += 1;
    }
    *pos > start
}

#[inline(always)]
fn integer_digits(bytes: &[u8], pos: &mut usize) {
    // Short integers usually end before a full block is worth checking.
    for _ in 0..4 {
        if !bytes.get(*pos).is_some_and(u8::is_ascii_digit) {
            return;
        }
        *pos += 1;
    }
    while let Some(block) = bytes[*pos..].first_chunk::<4>()
        && block
            .iter()
            .fold(true, |valid, b| valid & b.is_ascii_digit())
    {
        *pos += 4;
    }
    digits(bytes, pos);
}

// Keep the digit scan and the event kind in the scanner's control flow.
#[inline(always)]
fn number(bytes: &[u8], start: usize, pos: &mut usize) -> (EventKind, bool) {
    // The scanner already consumed the sign or the first digit.
    let integer = start + usize::from(bytes[start] == b'-');
    integer_digits(bytes, pos);
    let mut valid = match *pos - integer {
        0 => false,
        1 => true,
        _ => bytes[integer] != b'0',
    };
    let mut kind = EventKind::Integer;
    if bytes.get(*pos) == Some(&b'.') {
        kind = EventKind::Number;
        *pos += 1;
        valid &= digits(bytes, pos);
    }
    if matches!(bytes.get(*pos), Some(b'e' | b'E')) {
        kind = EventKind::Number;
        *pos += 1;
        if matches!(bytes.get(*pos), Some(b'+' | b'-')) {
            *pos += 1;
        }
        valid &= digits(bytes, pos);
    }
    (kind, valid)
}
