//! Fast, spec-compliant ECMAScript numeric literal parser.

use crate::token::TokenKind;

mod uscale;

/// Fast path for `TokenKind::DecimalInt`: pure ASCII digits `[0-9]+`,
/// no dot, no exponent, no `_`, no leading zero (except `"0"`).
#[inline(always)]
pub fn parse_decimal_int(raw: &[u8]) -> f64 {
    let len = raw.len();
    if len == 1 {
        return f64::from(raw[0] - b'0');
    }
    if len <= 15 {
        // <= 15 decimal digits always fits exactly in both u64 and IEEE-754 f64 (53-bit mantissa).
        let mut val = 0u64;
        let mut i = 0;
        while i < len {
            val = val * 10 + u64::from(raw[i] - b'0');
            i += 1;
        }
        return val as f64;
    }
    parse_decimal_int_slow(raw)
}

#[cold]
#[inline(never)]
fn parse_decimal_int_slow(raw: &[u8]) -> f64 {
    if raw.len() <= uscale::MAX_DIGITS {
        let mut val = 0u64;
        for &b in raw {
            val = val * 10 + u64::from(b - b'0');
        }
        return val as f64;
    }
    uscale::parse(raw)
}

/// Converts any lexer-validated numeric literal token into its IEEE-754 `f64` value.
#[inline]
pub fn parse_number_literal(kind: TokenKind, raw: &str) -> f64 {
    let bytes = raw.as_bytes();
    if kind == TokenKind::DecimalInt {
        return parse_decimal_int(bytes);
    }
    parse_non_int_literal(kind, bytes)
}

#[cold]
#[inline(never)]
fn parse_non_int_literal(kind: TokenKind, bytes: &[u8]) -> f64 {
    match kind {
        TokenKind::Number => parse_decimal_literal(bytes),
        TokenKind::HexInt => parse_radix(&bytes[2..], 16, 16),
        TokenKind::OctalInt => {
            let digits = if matches!(bytes.get(1), Some(b'o' | b'O')) {
                &bytes[2..]
            } else {
                &bytes[1..]
            };
            parse_radix(digits, 8, 21)
        }
        TokenKind::BinaryInt => parse_radix(&bytes[2..], 2, 64),
        TokenKind::DecimalInt => parse_decimal_int(bytes),
        _ => 0.0,
    }
}

fn parse_decimal_literal(bytes: &[u8]) -> f64 {
    if bytes.len() > uscale::MAX_DIGITS {
        return uscale::parse(bytes);
    }
    parse_short_decimal(bytes)
}

fn parse_short_decimal(mut digits: &[u8]) -> f64 {
    let mut mantissa = 0u64;
    loop {
        let (next, suffix) = short_digits(mantissa, digits);
        mantissa = next;
        match suffix {
            [] => return mantissa as f64,
            [b'.', fraction @ ..] => return short_fraction(mantissa, fraction),
            [b'_', rest @ ..] => digits = rest,
            _ => return finish_exponent(mantissa, 0, suffix),
        }
    }
}

#[inline]
fn short_digits(mut mantissa: u64, mut bytes: &[u8]) -> (u64, &[u8]) {
    while let Some((&b, rest)) = bytes.split_first() {
        if b.is_ascii_digit() {
            mantissa = mantissa * 10 + u64::from(b - b'0');
            bytes = rest;
        } else {
            break;
        }
    }
    (mantissa, bytes)
}

fn short_fraction(mut mantissa: u64, mut fraction: &[u8]) -> f64 {
    let mut places = 0u32;
    loop {
        let (next, suffix) = short_digits(mantissa, fraction);
        mantissa = next;
        places += (fraction.len() - suffix.len()) as u32;
        match suffix {
            [] => return uscale::from_parts(mantissa, -i64::from(places)),
            [b'_', rest @ ..] => fraction = rest,
            _ => return finish_exponent(mantissa, places, suffix),
        }
    }
}

#[inline(never)]
fn finish_exponent(mantissa: u64, places: u32, suffix: &[u8]) -> f64 {
    let power = uscale::apply_exponent(-i64::from(places), suffix);
    uscale::from_parts(mantissa, power)
}

fn parse_radix(bytes: &[u8], radix: u8, max_fast_len: usize) -> f64 {
    if bytes.len() > max_fast_len {
        return parse_radix_slow(bytes, radix);
    }
    let mut value = 0u64;
    for &b in bytes {
        if b != b'_' {
            value = value * u64::from(radix) + u64::from(radix_digit(b));
        }
    }
    value as f64
}

#[cold]
#[inline(never)]
fn parse_radix_slow(bytes: &[u8], radix: u8) -> f64 {
    const SIGNIFICAND_BITS: usize = f64::MANTISSA_DIGITS as usize;
    const MAX_EXPONENT: usize = f64::MAX_EXP as usize - 1;
    const EXPONENT_BIAS: u64 = 1023;

    let bits_per_digit = radix.trailing_zeros();
    let mut significand = 0u64;
    let mut bit_length = 0usize;
    let mut guard = false;
    let mut sticky = false;
    let mut started = false;

    for &byte in bytes {
        if byte == b'_' {
            continue;
        }
        let digit = radix_digit(byte);
        let digit_bits = if started {
            bits_per_digit
        } else {
            if digit == 0 {
                continue;
            }
            started = true;
            u8::BITS - digit.leading_zeros()
        };

        for shift in (0..digit_bits).rev() {
            let bit = (digit >> shift) & 1;
            if bit_length < SIGNIFICAND_BITS {
                significand = (significand << 1) | u64::from(bit);
            } else if bit_length == SIGNIFICAND_BITS {
                guard = bit != 0;
            } else {
                sticky |= bit != 0;
            }
            bit_length += 1;
        }
    }

    if !started {
        return 0.0;
    }
    if bit_length <= SIGNIFICAND_BITS {
        return significand as f64;
    }

    let mut exponent = bit_length - 1;
    if guard && (sticky || (significand & 1) != 0) {
        significand += 1;
        if significand == (1_u64 << SIGNIFICAND_BITS) {
            significand >>= 1;
            exponent += 1;
        }
    }
    if exponent > MAX_EXPONENT {
        return f64::INFINITY;
    }
    let biased = (exponent as u64) + EXPONENT_BIAS;
    let fraction = significand & ((1_u64 << (SIGNIFICAND_BITS - 1)) - 1);
    f64::from_bits((biased << (SIGNIFICAND_BITS - 1)) | fraction)
}

#[inline(always)]
fn radix_digit(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => 0,
    }
}
