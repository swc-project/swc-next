//! Binary64 parsing with [Russ Cox's unrounded scaling algorithm][fpfmt].
//!
//! [fpfmt]: https://github.com/rsc/fpfmt/blob/ec108cbb39e2cae8e1961d79ba34bd9cc8249f80/fpfmt.go#L114

use std::cmp::Ordering;

mod midpoint;
mod powers;

const MAX_DIGITS: usize = 19;

/// Converts a decimal literal already validated by the lexer to its nearest binary64 value.
#[inline(never)]
pub(super) fn parse(bytes: &[u8]) -> f64 {
    let mut decimal = Decimal::default();
    let (mut rest, integer_digits) = decimal.read_digits(bytes);
    if let Some(fraction) = rest.strip_prefix(b".") {
        rest = decimal.read_digits(fraction).0;
    }
    if decimal.prefix == 0 {
        return 0.0;
    }

    // Place the decimal point relative to the digits retained in the prefix.
    let power = integer_digits as i64 - decimal.leading_zeros as i64 - decimal.kept as i64;
    let power = apply_exponent(power, rest);
    if power < i64::from(powers::MIN) {
        return 0.0;
    }
    if power > i64::from(powers::MAX) {
        return f64::INFINITY;
    }
    let power = power as i32;
    let lower = to_f64(decimal.prefix, power);
    if !decimal.nonzero_tail {
        return lower;
    }

    // With 19 significant digits, one unit in the last decimal place is
    // smaller than a binary64 ulp. The endpoints round to equal or adjacent values.
    let upper = to_f64(decimal.prefix + 1, power);
    if lower == upper {
        return lower;
    }
    debug_assert_eq!(lower.to_bits() + 1, upper.to_bits());
    let mantissa = &bytes[..bytes.len() - rest.len()];
    match midpoint::compare(mantissa, MAX_DIGITS as i32 + power, lower) {
        Ordering::Less => lower,
        Ordering::Equal if lower.to_bits() & 1 == 0 => lower,
        _ => upper,
    }
}

#[derive(Default)]
struct Decimal {
    prefix: u64,
    kept: usize,
    leading_zeros: usize,
    nonzero_tail: bool,
}

impl Decimal {
    /// Reads the integer or fractional digits, counting each digit across separators.
    #[inline]
    fn read_digits<'a>(&mut self, bytes: &'a [u8]) -> (&'a [u8], usize) {
        let mut rest = bytes;
        let mut separators = 0;
        loop {
            if self.prefix == 0 {
                let zeros = rest.iter().take_while(|&&byte| byte == b'0').count();
                self.leading_zeros += zeros;
                rest = &rest[zeros..];
            }
            let limit = rest.len().min(MAX_DIGITS - self.kept);
            let kept = read_prefix(&rest[..limit], &mut self.prefix);
            self.kept += kept;
            rest = &rest[kept..];
            if self.kept == MAX_DIGITS {
                let discarded = read_tail(rest, &mut self.nonzero_tail);
                rest = &rest[discarded..];
            }
            let Some(next) = rest.strip_prefix(b"_") else {
                break;
            };
            rest = next;
            separators += 1;
        }
        (rest, bytes.len() - rest.len() - separators)
    }
}

fn apply_exponent(power: i64, suffix: &[u8]) -> i64 {
    let Some((&marker, exponent)) = suffix.split_first() else {
        return power;
    };
    debug_assert!(matches!(marker, b'e' | b'E'));
    let (negative, digits) = match exponent {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    // A long fraction can offset a large exponent. Beyond this limit the sum
    // is outside the scale table even after accounting for that offset.
    let limit = power.abs() + i64::from(-powers::MIN);
    let mut magnitude = 0;
    for &digit in digits {
        if digit != b'_' {
            magnitude = magnitude * 10 + i64::from(digit - b'0');
            if magnitude > limit {
                break;
            }
        }
    }
    if negative {
        power - magnitude
    } else {
        power + magnitude
    }
}

fn eight_digits(chunk: &[u8; 8]) -> Option<u64> {
    let word = u64::from_le_bytes(*chunk);
    let digits = word.wrapping_sub(0x3030_3030_3030_3030);
    let high_bits = digits | word.wrapping_add(0x4646_4646_4646_4646);
    (high_bits & 0x8080_8080_8080_8080 == 0).then_some(digits)
}

fn read_prefix(bytes: &[u8], mantissa: &mut u64) -> usize {
    let mut rest = bytes;
    while let Some((chunk, tail)) = rest.split_first_chunk::<8>()
        && let Some(digits) = eight_digits(chunk)
    {
        // Combine adjacent decimal digits into pairs, then groups of four.
        let pairs = (digits * 10 + (digits >> 8)) & 0x00ff_00ff_00ff_00ff;
        let quads = (pairs * 100 + (pairs >> 16)) & 0x0000_ffff_0000_ffff;
        let block = u64::from(quads as u32) * 10_000 + (quads >> 32);
        *mantissa = *mantissa * 100_000_000 + block;
        rest = tail;
    }
    let mut count = bytes.len() - rest.len();
    for &byte in rest {
        if !byte.is_ascii_digit() {
            break;
        }
        *mantissa = *mantissa * 10 + u64::from(byte - b'0');
        count += 1;
    }
    count
}

fn read_tail(bytes: &[u8], nonzero: &mut bool) -> usize {
    let mut rest = bytes;
    while let Some((chunk, tail)) = rest.split_first_chunk::<8>()
        && let Some(digits) = eight_digits(chunk)
    {
        *nonzero |= digits != 0;
        rest = tail;
    }
    let mut count = bytes.len() - rest.len();
    for &byte in rest {
        if !byte.is_ascii_digit() {
            break;
        }
        *nonzero |= byte != b'0';
        count += 1;
    }
    count
}

fn to_f64(mantissa: u64, power: i32) -> f64 {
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

    #[test]
    fn long_decimals() {
        let leading_zeros = parse_decimal_literal(".000_000_000_000_000_000_001_230_000e21");
        assert_eq!(leading_zeros, 1.23);

        let fraction = format!(".{}1e1_001", "0".repeat(1000));
        assert_eq!(parse_decimal_literal(&fraction), 1.0);

        let integer = format!("1{}e-1_000", "0".repeat(1000));
        assert_eq!(parse_decimal_literal(&integer), 1.0);

        let even_midpoint = parse_decimal_literal("10000000000000001024");
        assert_eq!(even_midpoint, 1e19);

        let below_odd_midpoint = parse_decimal_literal("10000000000000003071");
        assert_eq!(below_odd_midpoint, 1e19_f64.next_up());

        let odd_midpoint = parse_decimal_literal("10000000000000003072");
        assert_eq!(odd_midpoint, 1e19_f64.next_up().next_up());

        let below_underflow = parse_decimal_literal("2.47032822920623272088e-324");
        assert_eq!(below_underflow.to_bits(), 0);

        let above_underflow = parse_decimal_literal("2.47032822920623272089e-324");
        assert_eq!(above_underflow.to_bits(), 1);

        let below_overflow = parse_decimal_literal("1.79769313486231580793e308");
        assert_eq!(below_overflow, f64::MAX);

        let above_overflow = parse_decimal_literal("1.79769313486231580794e308");
        assert_eq!(above_overflow, f64::INFINITY);
    }
}
