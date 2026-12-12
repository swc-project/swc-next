//! String, identifier, and template escape decoding helpers.

use memchr::memchr2;
use swc_next_allocator::wtf8::{CodePoint as Wtf8CodePoint, Wtf8Buf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CodePoint {
    pub len: u8,
    pub value: Wtf8CodePoint,
}

#[inline]
pub(crate) fn code_point_at(source: &[u8], i: usize) -> Option<CodePoint> {
    let first = *source.get(i)?;
    let len = if first < 0x80 {
        1
    } else if first & 0b1110_0000 == 0b1100_0000 {
        2
    } else if first & 0b1111_0000 == 0b1110_0000 {
        3
    } else if first & 0b1111_1000 == 0b1111_0000 {
        4
    } else {
        return None;
    };
    let s = std::str::from_utf8(source.get(i..i + len)?).ok()?;
    let ch = s.chars().next()?;
    Some(CodePoint {
        len: len as u8,
        value: Wtf8CodePoint::from_char(ch),
    })
}

#[inline(always)]
pub(crate) fn unicode_separator_len(source: &[u8], pos: usize) -> usize {
    if pos + 2 < source.len()
        && source[pos] == 0xE2
        && source[pos + 1] == 0x80
        && matches!(source[pos + 2], 0xA8 | 0xA9)
    {
        3
    } else {
        0
    }
}

#[inline]
pub(crate) fn is_multi_byte_space(cp: u32) -> bool {
    matches!(
        cp,
        0xFEFF | 0x00A0 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000 | 0x1680
    )
}

#[inline(always)]
pub(crate) fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ParsedCodePoint {
    pub value: Wtf8CodePoint,
    pub end: usize,
}

pub(crate) fn parse_octal(input: &[u8], start: usize) -> ParsedCodePoint {
    let mut value = 0u8;
    let mut i = start;
    let max = if input[start] <= b'3' { 3 } else { 2 };
    let mut count = 0usize;
    while i < input.len() && count < max {
        let b = input[i];
        if (b'0'..=b'7').contains(&b) {
            value = (value << 3) | (b - b'0');
            count += 1;
            i += 1;
        } else {
            break;
        }
    }
    ParsedCodePoint {
        value: Wtf8CodePoint::from_char(char::from(value)),
        end: i,
    }
}

pub(crate) fn parse_hex2(input: &[u8], start: usize) -> Option<ParsedCodePoint> {
    if start + 2 > input.len() {
        return None;
    }
    let hi = hex_val(input[start])?;
    let lo = hex_val(input[start + 1])?;
    Some(ParsedCodePoint {
        value: Wtf8CodePoint::from_u32((u32::from(hi) << 4) | u32::from(lo))?,
        end: start + 2,
    })
}

pub(crate) fn parse_hex4(input: &[u8], start: usize) -> Option<ParsedCodePoint> {
    if start + 4 > input.len() {
        return None;
    }
    let mut value = 0u32;
    for j in 0..4 {
        let digit = hex_val(input[start + j])?;
        value = (value << 4) | u32::from(digit);
    }
    Some(ParsedCodePoint {
        value: Wtf8CodePoint::from_u32(value)?,
        end: start + 4,
    })
}

pub(crate) fn parse_unicode_escape(input: &[u8], start: usize) -> Option<ParsedCodePoint> {
    if input.get(start) != Some(&b'{') {
        return parse_hex4(input, start);
    }
    let digit_start = start + 1;
    let mut value = 0u32;
    for (offset, &byte) in input[digit_start..].iter().enumerate() {
        if byte == b'}' {
            if offset == 0 {
                return None;
            }
            return Some(ParsedCodePoint {
                value: Wtf8CodePoint::from_u32(value)?,
                end: digit_start + offset + 1,
            });
        }
        let digit = hex_val(byte)?;
        value = (value << 4) | u32::from(digit);
        if value > 0x10FFFF {
            return None;
        }
    }
    None
}

pub fn decode_identifier_escapes<'a>(raw: &str, buf: &'a mut [u8]) -> Option<&'a [u8]> {
    let raw = raw.as_bytes();
    let mut out = 0usize;
    let mut i = 0usize;
    while i < raw.len() {
        if raw[i] == b'\\' && i + 1 < raw.len() && raw[i + 1] == b'u' {
            let parsed = parse_unicode_escape(raw, i + 2)?;
            let ch = parsed.value.to_char()?;
            let len = ch.len_utf8();
            if out + len > buf.len() {
                return None;
            }
            ch.encode_utf8(&mut buf[out..out + len]);
            out += len;
            i = parsed.end;
        } else {
            if out >= buf.len() {
                return None;
            }
            buf[out] = raw[i];
            out += 1;
            i += 1;
        }
    }
    Some(&buf[..out])
}

pub fn decode_string_escapes(raw: &str, is_template: bool, out: &mut Wtf8Buf) -> bool {
    out.clear();
    let bytes = raw.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let Some(offset) = memchr2(b'\\', b'\r', &bytes[i..]) else {
            out.push_str(&raw[i..]);
            break;
        };
        if offset > 0 {
            out.push_str(&raw[i..i + offset]);
            i += offset;
        }

        if bytes[i] == b'\r' {
            if is_template {
                out.push_char('\n');
                i += if bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
            } else {
                out.push_char('\r');
                i += 1;
            }
            continue;
        }

        // Backslash escape
        i += 1;
        if i >= bytes.len() {
            return false;
        }
        match bytes[i] {
            b'n' => {
                out.push_char('\n');
                i += 1;
            }
            b'r' => {
                out.push_char('\r');
                i += 1;
            }
            b't' => {
                out.push_char('\t');
                i += 1;
            }
            b'b' => {
                out.push_char('\x08');
                i += 1;
            }
            b'f' => {
                out.push_char('\x0C');
                i += 1;
            }
            b'v' => {
                out.push_char('\x0B');
                i += 1;
            }
            b'\\' | b'\'' | b'"' => {
                out.push_char(bytes[i] as char);
                i += 1;
            }
            b'\n' => {
                i += 1;
            }
            b'\r' => {
                i += if bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
            }
            0xE2 if unicode_separator_len(bytes, i) > 0 => {
                i += 3;
            }
            b'x' => {
                let Some(parsed) = parse_hex2(bytes, i + 1) else {
                    return false;
                };
                out.push(parsed.value);
                i = parsed.end;
            }
            b'u' => {
                let Some(parsed) = parse_unicode_escape(bytes, i + 1) else {
                    return false;
                };
                out.push(parsed.value);
                i = parsed.end;
            }
            b'0' => {
                if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                    if is_template {
                        return false;
                    }
                    let parsed = parse_octal(bytes, i);
                    out.push(parsed.value);
                    i = parsed.end;
                } else {
                    out.push_char('\0');
                    i += 1;
                }
            }
            b'1'..=b'7' => {
                if is_template {
                    return false;
                }
                let parsed = parse_octal(bytes, i);
                out.push(parsed.value);
                i = parsed.end;
            }
            b'8' | b'9' => {
                if is_template {
                    return false;
                }
                out.push_char(bytes[i] as char);
                i += 1;
            }
            _ => {
                let Some(cp) = code_point_at(bytes, i) else {
                    return false;
                };
                out.push(cp.value);
                i += cp.len as usize;
            }
        }
    }
    true
}
