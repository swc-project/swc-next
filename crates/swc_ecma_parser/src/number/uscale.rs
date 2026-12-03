//! Binary64 parsing with [Russ Cox's unrounded scaling algorithm][fpfmt].
//!
//! [fpfmt]: https://github.com/rsc/fpfmt/blob/ec108cbb39e2cae8e1961d79ba34bd9cc8249f80/fpfmt.go#L114

mod powers;

/// Parses a validated, separator-free decimal. A longer mantissa needs the
/// general parser because digits beyond the nineteenth can decide a tie.
pub(super) fn parse(bytes: &[u8]) -> Option<f64> {
    // Nineteen digits, an optional point, and one byte to detect a longer mantissa.
    let prefix = &bytes[..bytes.len().min(21)];
    let mut mantissa = 0;
    let integer = read_digits(prefix, &mut mantissa);
    let (places, end) = if let Some(fraction) = prefix[integer..].strip_prefix(b".") {
        let places = read_digits(fraction, &mut mantissa);
        (places, integer + 1 + places)
    } else {
        (0, integer)
    };
    if integer + places > 19 {
        return None;
    }
    let mut power = -(places as i32);
    if let Some((&marker, exponent)) = bytes[end..].split_first() {
        debug_assert!(matches!(marker, b'e' | b'E'));
        let (negative, digits) = match exponent {
            [b'-', digits @ ..] => (true, digits),
            [b'+', digits @ ..] => (false, digits),
            digits => (false, digits),
        };
        let mut magnitude = 0;
        for &digit in digits {
            magnitude = magnitude * 10 + i32::from(digit - b'0');
            // At most 19 fractional places can offset this exponent.
            if magnitude > 400 {
                break;
            }
        }
        power += if negative { -magnitude } else { magnitude };
    }
    Some(to_f64(mantissa, power))
}

fn read_digits(bytes: &[u8], mantissa: &mut u64) -> usize {
    let mut rest = bytes;
    while let Some((chunk, tail)) = rest.split_first_chunk::<8>() {
        let word = u64::from_le_bytes(*chunk);
        let digits = word.wrapping_sub(0x3030_3030_3030_3030);
        if (digits | word.wrapping_add(0x4646_4646_4646_4646)) & 0x8080_8080_8080_8080 != 0 {
            break;
        }
        // Combine adjacent decimal digits into pairs, then groups of four.
        let pairs = (digits * 10 + (digits >> 8)) & 0x00ff_00ff_00ff_00ff;
        let quads = (pairs * 100 + (pairs >> 16)) & 0x0000_ffff_0000_ffff;
        let block = u64::from(quads as u32) * 10_000 + (quads >> 32);
        *mantissa = mantissa.wrapping_mul(100_000_000).wrapping_add(block);
        rest = tail;
    }
    let mut count = bytes.len() - rest.len();
    for &byte in rest {
        if !byte.is_ascii_digit() {
            break;
        }
        // The caller discards this value when the digits do not fit.
        *mantissa = mantissa
            .wrapping_mul(10)
            .wrapping_add(u64::from(byte - b'0'));
        count += 1;
    }
    count
}

fn to_f64(mantissa: u64, power: i32) -> f64 {
    if mantissa == 0 || power < powers::MIN {
        return 0.0;
    }
    if power > powers::MAX {
        return f64::INFINITY;
    }
    if power == 0 {
        return mantissa as f64;
    }

    const PRECISION: i32 = f64::MANTISSA_DIGITS as i32;
    const MIN_EXPONENT: i32 = f64::MIN_EXP - PRECISION;
    const MAX_EXPONENT: i32 = f64::MAX_EXP - PRECISION;

    let leading_zeros = mantissa.leading_zeros();
    let bits = (u64::BITS - leading_zeros) as i32;
    let exponent = bits + powers::log2_pow10(power) - PRECISION;
    let mut binary_exponent = exponent.max(MIN_EXPONENT);
    // Normal values leave room for one carry bit and two rounding bits.
    // Subnormal values shift out additional bits before rounding.
    let shift = (u64::BITS as i32 - PRECISION - 3) + (binary_exponent - exponent);
    if shift >= u64::BITS as i32 {
        return 0.0;
    }
    let factor = powers::TABLE[(power - powers::MIN) as usize];
    let mut scaled = unrounded_scale(mantissa << leading_zeros, factor, shift as u32);
    if scaled >= (4_u64 << PRECISION) - 2 {
        scaled = (scaled >> 1) | (scaled & 1);
        binary_exponent += 1;
    }
    if binary_exponent > MAX_EXPONENT {
        return f64::INFINITY;
    }
    let significand = (scaled + 1 + ((scaled >> 2) & 1)) >> 2;
    // For a normal value the implicit leading bit increments the biased
    // exponent. For a subnormal the exponent field stays zero.
    let exponent_bits = ((binary_exponent - MIN_EXPONENT) as u64) << (PRECISION - 1);
    f64::from_bits(exponent_bits + significand)
}

/// The bottom two bits distinguish exact, below-half, halfway, and above-half.
fn unrounded_scale(mantissa: u64, (high, correction): (u64, u64), shift: u32) -> u64 {
    let product = u128::from(mantissa) * u128::from(high);
    let mut upper = (product >> 64) as u64;
    let mut sticky = 1;
    if upper & ((1_u64 << shift) - 1) == 0 {
        // Only a product on a rounding boundary needs the low half of the scale factor.
        let adjust = (u128::from(mantissa) * u128::from(correction)) >> 64;
        let (remainder, borrow) = (product as u64).overflowing_sub(adjust as u64);
        upper -= u64::from(borrow);
        sticky = u64::from(remainder > 1);
    }
    (upper >> shift) | sticky
}

#[cfg(test)]
mod tests {
    use super::super::parse_decimal_literal;

    #[test]
    fn decimal_rounding() {
        assert_eq!(
            parse_decimal_literal("90071992547409930e-1"),
            9007199254740992.0
        );

        assert_eq!(
            parse_decimal_literal("90071992547409950e-1"),
            9007199254740996.0
        );

        assert_eq!(
            parse_decimal_literal("2.4703282292062327e-324").to_bits(),
            0
        );

        assert_eq!(
            parse_decimal_literal("2.4703282292062328e-324").to_bits(),
            1
        );

        assert_eq!(parse_decimal_literal("1.7976931348623158e308"), f64::MAX);

        assert_eq!(
            parse_decimal_literal("1.7976931348623159e308"),
            f64::INFINITY
        );

        let above_halfway = "1.00000000000000011102230246251565404236316680908203126";
        assert_eq!(parse_decimal_literal(above_halfway), 1.0_f64.next_up());
    }
}
