//! Parsing JavaScript numeric literals into their ECMAScript `Number` value.

use crate::TokenTag;

mod uscale;

/// Converts a decimal Number token already validated by the lexer.
#[inline]
pub(crate) fn parse_decimal_literal(raw: &str) -> f64 {
    let bytes = raw.as_bytes();
    // A one-byte numeric literal is always a decimal digit.
    if let [digit] = bytes {
        return f64::from(decimal_digit(*digit));
    }
    if (2..=9).contains(&bytes.len())
        && let Some(value) = parse_short_decimal_int(bytes)
    {
        return f64::from(value);
    }
    parse_decimal_literal_slow(bytes)
}

/// Converts a non-decimal Number token (`HexLiteral`, `OctalLiteral`, `BinaryLiteral`)
/// already validated by the lexer.
#[cold]
#[inline(never)]
pub(crate) fn parse_non_decimal_literal(tag: TokenTag, raw: &str) -> f64 {
    match tag {
        TokenTag::HexLiteral => parse_hex_literal(raw),
        TokenTag::OctalLiteral => parse_octal_literal(raw),
        TokenTag::BinaryLiteral => parse_binary_literal(raw),
        _ => unreachable!(),
    }
}

#[inline]
fn parse_short_decimal_int(bytes: &[u8]) -> Option<u32> {
    let mut value = 0_u32;
    for &byte in bytes {
        let digit = byte.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        value = value * 10 + u32::from(digit);
    }
    Some(value)
}

#[inline(never)]
fn parse_decimal_literal_slow(bytes: &[u8]) -> f64 {
    // A spelling of at most 19 bytes has a complete significand that fits in u64.
    if bytes.len() > uscale::MAX_DIGITS {
        return uscale::parse(bytes);
    }
    parse_short_decimal(bytes)
}

fn parse_short_decimal(mut digits: &[u8]) -> f64 {
    let mut mantissa = 0;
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
    while let Some((chunk, rest)) = bytes.split_first_chunk::<2>()
        && let Some(value) = digit_pair(chunk)
    {
        mantissa = mantissa * 100 + value;
        bytes = rest;
    }
    // The first incomplete group can contain at most one more digit.
    if let Some((&byte, rest)) = bytes.split_first()
        && byte.is_ascii_digit()
    {
        mantissa = mantissa * 10 + u64::from(decimal_digit(byte));
        bytes = rest;
    }
    (mantissa, bytes)
}

/// Only digits in a lexer-validated decimal literal have a high nibble of 3.
#[inline]
fn digit_pair(chunk: &[u8; 2]) -> Option<u64> {
    let word = u16::from_le_bytes(*chunk);
    let digits = word & 0x0f0f;
    (word & 0xf0f0 == 0x3030).then_some(u64::from((digits & 15) * 10 + (digits >> 8)))
}

#[inline(never)]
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

#[inline(never)]
fn parse_hex_literal(raw: &str) -> f64 {
    parse_radix(&raw[2..], 16, 16)
}

#[inline(never)]
fn parse_octal_literal(raw: &str) -> f64 {
    let bytes = raw.as_bytes();
    let digits = if matches!(bytes.get(1), Some(b'o' | b'O')) {
        &raw[2..]
    } else {
        &raw[1..]
    };
    parse_radix(digits, 8, 21)
}

#[inline(never)]
fn parse_binary_literal(raw: &str) -> f64 {
    parse_radix(&raw[2..], 2, 64)
}

fn parse_radix(raw: &str, radix: u8, max_fast_len: usize) -> f64 {
    if raw.len() > max_fast_len {
        return parse_radix_slow(raw, radix);
    }

    let mut value = 0_u64;
    for byte in raw.bytes() {
        if byte != b'_' {
            value *= u64::from(radix);
            value += u64::from(radix_digit(byte));
        }
    }
    value as f64
}

#[cold]
#[inline(never)]
fn parse_radix_slow(raw: &str, radix: u8) -> f64 {
    debug_assert!(radix.is_power_of_two());

    // These radices encode an integer as fixed-width bit groups. Retain its
    // leading significand plus guard and sticky bits, then round exactly once.
    const SIGNIFICAND_BITS: usize = f64::MANTISSA_DIGITS as usize;
    const MAX_EXPONENT: usize = f64::MAX_EXP as usize - 1;
    const EXPONENT_BIAS: u64 = 1023;

    let bits_per_digit = radix.trailing_zeros();
    let mut significand = 0_u64;
    let mut bit_length = 0_usize;
    let mut guard = false;
    let mut sticky = false;
    let mut started = false;

    for byte in raw.bytes() {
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
            let bit = u64::from((digit >> shift) & 1);
            if bit_length < SIGNIFICAND_BITS {
                significand = (significand << 1) | bit;
            } else if bit_length == SIGNIFICAND_BITS {
                guard = bit != 0;
            } else {
                sticky |= bit != 0;
            }
            bit_length += 1;
            if bit_length > MAX_EXPONENT + 1 {
                return f64::INFINITY;
            }
        }
    }

    if bit_length == 0 {
        return 0.0;
    }
    if bit_length <= SIGNIFICAND_BITS {
        return significand as f64;
    }

    let round_up = guard && (sticky || significand & 1 != 0);
    let mut exponent = bit_length - 1;
    if round_up {
        significand += 1;
        if significand == 1 << SIGNIFICAND_BITS {
            significand >>= 1;
            exponent += 1;
        }
    }
    if exponent > MAX_EXPONENT {
        return f64::INFINITY;
    }

    let exponent = exponent as u64 + EXPONENT_BIAS;
    let fraction_mask = (1_u64 << (SIGNIFICAND_BITS - 1)) - 1;
    f64::from_bits((exponent << (SIGNIFICAND_BITS - 1)) | (significand & fraction_mask))
}

#[inline]
fn decimal_digit(byte: u8) -> u8 {
    debug_assert!(byte.is_ascii_digit());
    byte & 15
}

#[inline]
fn radix_digit(byte: u8) -> u8 {
    debug_assert!(byte.is_ascii_hexdigit());
    if byte.is_ascii_digit() {
        byte & 15
    } else {
        (byte & 15) + 9
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_binary_literal, parse_decimal_literal, parse_hex_literal, parse_octal_literal,
    };

    #[test]
    fn short_decimal_integers() {
        assert_eq!(parse_decimal_literal("0").to_bits(), 0.0_f64.to_bits());
        assert_eq!(parse_decimal_literal("9"), 9.0);
        assert_eq!(parse_decimal_literal("10"), 10.0);
        assert_eq!(parse_decimal_literal("08"), 8.0);
        assert_eq!(parse_decimal_literal("65536"), 65536.0);
        assert_eq!(parse_decimal_literal("999999999"), 999_999_999.0);
        assert_eq!(parse_decimal_literal("1000000000"), 1_000_000_000.0);
        assert_eq!(parse_decimal_literal("0.5"), 0.5);
        assert_eq!(parse_decimal_literal(".5"), 0.5);
        assert_eq!(parse_decimal_literal("1e5"), 1e5);
        assert_eq!(parse_decimal_literal("1_000"), 1000.0);
    }

    #[test]
    fn decimal_fractions() {
        assert_eq!(parse_decimal_literal("12_3.4_56"), 123.456);

        assert_eq!(parse_decimal_literal(".000000000000000001"), 1e-18);

        // Rounding the mantissa to f64 before division would produce 900719925474099.6.
        assert_eq!(
            parse_decimal_literal("900719925474099.5"),
            900719925474099.5
        );
    }

    #[test]
    fn numeric_separators() {
        assert_eq!(parse_decimal_literal("1_234.5_678e9_0"), 1.2345678e93);

        let grouped = parse_decimal_literal("18_446_744_073_709_553_665");
        assert_eq!(grouped.to_bits(), 0x43f0_0000_0000_0001);
    }

    #[test]
    fn parse_slow_radix_boundaries() {
        let binary = format!("0b1{}1", "0".repeat(63));
        assert_eq!(
            parse_binary_literal(&binary).to_bits(),
            0x43f0_0000_0000_0000
        );
        assert_eq!(
            parse_octal_literal("0o2000000000000000000001").to_bits(),
            0x43f0_0000_0000_0000
        );
        assert_eq!(
            parse_hex_literal("0x10000000000000001").to_bits(),
            0x43f0_0000_0000_0000
        );

        // Halfway values round toward the result with an even significand.
        assert_eq!(
            parse_hex_literal("0x10000000000000800").to_bits(),
            0x43f0_0000_0000_0000
        );
        assert_eq!(
            parse_hex_literal("0x10000000000001800").to_bits(),
            0x43f0_0000_0000_0002
        );
        assert!(parse_hex_literal(&format!("0x{}", "f".repeat(256))).is_infinite());
    }
}
