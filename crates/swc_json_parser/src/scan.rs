use swc_next_simd::{
    cmp::{SimdPartialEq, SimdPartialOrd},
    mask8x16, u8x16,
};

use crate::{ErrorKind, Event, EventKind, Response, Sink, Span, parser::Parser};

impl<R: Response, S: Sink<R>> Parser<'_, S, R> {
    pub(super) fn span_from(&self, start: usize) -> Span {
        // parse checks the source length before scanning starts.
        (start as u32..self.pos as u32).into()
    }

    #[inline(always)]
    pub fn scan(&mut self) -> Result<Option<Event>, R::Break> {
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
                self.pos += memchr::memchr2(b'\r', b'\n', &bytes[self.pos..])
                    .unwrap_or(bytes.len() - self.pos);
                LineComment
            }
            b'/' if bytes.get(self.pos) == Some(&b'*') => {
                self.pos += 1;
                if let Some(len) = block_comment_len(&bytes[self.pos..]) {
                    self.pos += len;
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
    fn string(&mut self, start: usize) -> Result<(), R::Break> {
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

    fn escape(&mut self) -> Result<(), R::Break> {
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
        self.sink.escape(span, valid).into_result()
    }
}

/// Count bytes after the opening delimiter through the first closing delimiter.
fn block_comment_len(bytes: &[u8]) -> Option<usize> {
    let mut pos = 0;
    // One byte of lookahead covers delimiters crossing either vector boundary.
    while let Some(block) = bytes[pos..].first_chunk::<33>() {
        let first = block_comment_mask(block);
        let second = block_comment_mask(&block[16..]);
        if !(first | second).any() {
            pos += 32;
            continue;
        }
        if let Some(index) = first.first_set() {
            return Some(pos + index + 2);
        }
        return second.first_set().map(|index| pos + 16 + index + 2);
    }
    bytes[pos..]
        .windows(2)
        .position(|pair| pair == b"*/")
        .map(|index| pos + index + 2)
}

#[inline]
fn block_comment_mask(bytes: &[u8]) -> mask8x16 {
    let stars = u8x16::from_slice(bytes).simd_eq(u8x16::splat(b'*'));
    let slashes = u8x16::from_slice(&bytes[1..]).simd_eq(u8x16::splat(b'/'));
    stars & slashes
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
    if first == b' ' && bytes.get(pos + 1).is_some_and(|b| *b > b' ') {
        return pos + 1;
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

    // Short indents usually end within four blocks. The tail handles
    // partial blocks, mixed whitespace and blank lines.
    for _ in 0..4 {
        if !bytes[pos..]
            .first_chunk::<4>()
            .is_some_and(|word| *word == [b' '; 4] || *word == [b'\t'; 4])
        {
            return skip_whitespace_tail(bytes, pos);
        }
        pos += 4;
    }
    skip_spaces(bytes, pos)
}

#[inline]
fn skip_spaces(bytes: &[u8], mut pos: usize) -> usize {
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
    // A partial indent block has at most three bytes before the next
    // token. Check that token before starting a wider whitespace scan.
    for _ in 0..4 {
        if !matches!(bytes.get(pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            return pos;
        }
        pos += 1;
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
#[inline(always)]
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

/// The first 16 bytes are clean.
#[inline(always)]
fn long_string_run(bytes: &[u8]) -> usize {
    let mut pos = 16;
    // Probe the next two pairs one block at a time. Most values end here,
    // so locating the first hit directly avoids scanning the pair twice.
    while pos < 80
        && let Some(block) = bytes[pos..].first_chunk::<16>()
    {
        if let Some(index) = string_mask(block).first_set() {
            return pos + index;
        }
        pos += 16;
    }
    // Check wider chunks for longer values and locate the hit in the tail.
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

#[inline(always)]
fn digits(bytes: &[u8], pos: &mut usize) -> bool {
    // Most integers and exponents end early. Longer runs, including
    // fractions, can be checked a block at a time.
    let start = *pos;
    for _ in 0..4 {
        if !bytes.get(*pos).is_some_and(u8::is_ascii_digit) {
            return *pos > start;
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
    while bytes.get(*pos).is_some_and(u8::is_ascii_digit) {
        *pos += 1;
    }
    true
}

// Keep the digit scan and the event kind in the scanner's control flow.
#[inline(always)]
fn number(bytes: &[u8], start: usize, pos: &mut usize) -> (EventKind, bool) {
    // The scanner already consumed the sign or the first digit.
    let integer = start + usize::from(bytes[start] == b'-');
    digits(bytes, pos);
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
