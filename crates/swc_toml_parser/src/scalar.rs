//! Classify a complete unquoted value. All checks use its spelling so that
//! formatting and highlighting never depend on machine numeric limits.

use crate::{ErrorKind as Error, IntegerRadix as Radix, ScalarKind as S, TokenKind as K, Version};

pub fn classify(bytes: &[u8], version: Version) -> (K, Option<Error>) {
    match bytes {
        b"true" | b"false" => (K::Scalar(S::Boolean), None),
        b"inf" | b"+inf" | b"-inf" | b"nan" | b"+nan" | b"-nan" => (K::Scalar(S::Float), None),
        _ if date_prefix(bytes) || time_prefix(bytes) => {
            let (kind, error) = datetime(bytes, version);
            (K::Scalar(kind), error)
        }
        [b'+' | b'-' | b'0'..=b'9' | b'.', ..] => {
            let (kind, valid) = number(bytes);
            (K::Scalar(kind), (!valid).then_some(Error::InvalidNumber))
        }
        _ => (K::Invalid, Some(Error::ExpectedValue)),
    }
}

fn number(bytes: &[u8]) -> (S, bool) {
    let radix = match bytes {
        [b'0', b'x', ..] => Radix::Hex,
        [b'0', b'o', ..] => Radix::Oct,
        [b'0', b'b', ..] => Radix::Bin,
        _ => Radix::Dec,
    };
    if radix != Radix::Dec {
        return (S::Integer(radix), digits(&bytes[2..], radix));
    }
    let mut parts = unsigned(bytes).splitn(2, |b| matches!(b, b'e' | b'E'));
    let mantissa = parts.next().unwrap();
    let exponent = parts.next();
    let mut parts = mantissa.splitn(2, |&b| b == b'.');
    let integer = parts.next().unwrap();
    let fraction = parts.next();
    let kind = if fraction.is_some() || exponent.is_some() {
        S::Float
    } else {
        S::Integer(Radix::Dec)
    };
    let valid = (integer.len() == 1 || !integer.starts_with(b"0"))
        && digits(integer, Radix::Dec)
        && fraction.is_none_or(|part| digits(part, Radix::Dec))
        && exponent.is_none_or(|part| digits(unsigned(part), Radix::Dec));
    (kind, valid)
}

fn unsigned(bytes: &[u8]) -> &[u8] {
    match bytes {
        [b'+' | b'-', rest @ ..] => rest,
        _ => bytes,
    }
}

fn digits(bytes: &[u8], radix: Radix) -> bool {
    let mut after_digit = false;
    for &b in bytes {
        if b == b'_' && after_digit {
            after_digit = false;
            continue;
        }
        let valid = match radix {
            Radix::Dec => b.is_ascii_digit(),
            Radix::Hex => b.is_ascii_hexdigit(),
            Radix::Oct => matches!(b, b'0'..=b'7'),
            Radix::Bin => matches!(b, b'0' | b'1'),
        };
        if !valid {
            return false;
        }
        after_digit = true;
    }
    after_digit
}

pub fn date_prefix(bytes: &[u8]) -> bool {
    bytes.get(4) == Some(&b'-') && bytes[..4].iter().all(u8::is_ascii_digit)
}

pub fn time_prefix(bytes: &[u8]) -> bool {
    bytes.get(2) == Some(&b':') && bytes[..2].iter().all(u8::is_ascii_digit)
}

// These bounds check individual fields. Month lengths and leap seconds
// require calendar knowledge and are left to the value decoder.
fn pair(bytes: &[u8]) -> Option<u8> {
    let &[a, b] = bytes else { return None };
    if a.is_ascii_digit() && b.is_ascii_digit() {
        Some((a - b'0') * 10 + (b - b'0'))
    } else {
        None
    }
}

fn date(bytes: &[u8]) -> bool {
    bytes.len() == 10
        && bytes[7] == b'-'
        && matches!(pair(&bytes[5..7]), Some(1..=12))
        && matches!(pair(&bytes[8..]), Some(1..=31))
}

fn hour_minute(bytes: &[u8]) -> bool {
    bytes.len() == 5
        && bytes[2] == b':'
        && matches!(pair(&bytes[..2]), Some(0..=23))
        && matches!(pair(&bytes[3..]), Some(0..=59))
}

fn datetime(bytes: &[u8], version: Version) -> (S, Option<Error>) {
    let has_date = date_prefix(bytes);
    let mut time = bytes;
    if has_date {
        if !matches!(bytes.get(10), Some(b'T' | b't' | b' ')) {
            return (
                S::LocalDate,
                (!date(bytes)).then_some(Error::InvalidDateTime),
            );
        }
        time = &bytes[11..];
    }
    let mut kind = if has_date {
        S::LocalDateTime
    } else {
        S::LocalTime
    };
    let mut valid = !has_date || date(&bytes[..10]);
    if has_date {
        match time {
            [rest @ .., b'Z' | b'z'] => {
                kind = S::OffsetDateTime;
                time = rest;
            }
            [rest @ .., b'+' | b'-', _, _, _, _, _] => {
                kind = S::OffsetDateTime;
                valid &= hour_minute(&time[time.len() - 5..]);
                time = rest;
            }
            _ => {}
        }
    }
    let Some((hm, tail)) = time.split_at_checked(5) else {
        return (kind, Some(Error::InvalidDateTime));
    };
    valid &= hour_minute(hm);
    valid &= match tail {
        [] => true,
        [b':', _, _, fraction @ ..] => {
            matches!(pair(&tail[1..3]), Some(0..=60))
                && (fraction.is_empty()
                    || matches!(fraction, [b'.', digits @ ..] if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit)))
        }
        _ => false,
    };
    let error = if !valid {
        Some(Error::InvalidDateTime)
    } else if tail.is_empty() && version == Version::V1_0 {
        Some(Error::MissingSeconds)
    } else {
        None
    };
    (kind, error)
}
