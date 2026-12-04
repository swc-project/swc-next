//! Exact comparison with the rounding boundary between adjacent binary64 values.

use std::cmp::Ordering;

const LIMB_DIGITS: usize = 9;
const BASE: u64 = 10_u64.pow(LIMB_DIGITS as u32);
// The largest coefficient has 54 bits and the smallest binary power is -1075.
// Multiplying that coefficient by 5^1075 needs at most 768 decimal digits.
const MAX_LIMBS: usize = 768_usize.div_ceil(LIMB_DIGITS);

/// Compares a decimal in `[10^(decimal_order - 1), 10^decimal_order)` with the midpoint above `lower`.
#[cold]
pub(super) fn compare(mantissa: &[u8], decimal_order: i32, lower: f64) -> Ordering {
    let mut buffer = [0; MAX_LIMBS];
    let (limbs, power) = decimal_midpoint(lower, &mut buffer);
    let mut width = limbs[limbs.len() - 1].ilog10() as usize + 1;
    let midpoint_digits = (limbs.len() - 1) * LIMB_DIGITS + width;
    let midpoint_order = midpoint_digits as i32 + power;
    if decimal_order != midpoint_order {
        return decimal_order.cmp(&midpoint_order);
    }

    // At the same decimal order, compare digits from most significant to least,
    // padding the shorter decimal with zeros.
    let mut digits = mantissa
        .iter()
        .copied()
        .filter(u8::is_ascii_digit)
        .skip_while(|&b| b == b'0');
    for &limb in limbs.iter().rev() {
        let mut group = 0;
        for _ in 0..width {
            group = group * 10 + u32::from(digits.next().unwrap_or(b'0') - b'0');
        }
        if group != limb {
            return group.cmp(&limb);
        }
        width = LIMB_DIGITS;
    }
    if digits.any(|b| b != b'0') {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Returns the midpoint as a base-10^9 coefficient, least significant limb first,
/// and a decimal exponent.
fn decimal_midpoint(lower: f64, limbs: &mut [u32; MAX_LIMBS]) -> (&[u32], i32) {
    const FRACTION_BITS: u32 = f64::MANTISSA_DIGITS - 1;
    let bits = lower.to_bits();
    let exponent = (bits >> FRACTION_BITS) as i32;
    let fraction = bits & ((1 << FRACTION_BITS) - 1);
    let significand = if exponent == 0 {
        fraction
    } else {
        fraction | (1 << FRACTION_BITS)
    };

    // Given lower = m * 2^e, the midpoint is (2m + 1) * 2^(e - 1).
    // This also gives the underflow and overflow thresholds at zero and f64::MAX.
    let coefficient = 2 * significand + 1;
    let power = exponent.max(1) - (f64::MAX_EXP - 1) - f64::MANTISSA_DIGITS as i32;

    limbs[0] = (coefficient % BASE) as u32;
    limbs[1] = (coefficient / BASE) as u32;
    let mut len = if limbs[1] == 0 { 1 } else { 2 };

    // For a negative power, 2^-k = 5^k * 10^-k. Each multiplier is smaller
    // than BASE, so the carry from each multiplication fits in one limb.
    let (factor, step) = if power < 0 { (5_u32, 12) } else { (2_u32, 29) };
    let full_chunk = factor.pow(step);
    let mut remaining = power.unsigned_abs();
    while remaining != 0 {
        let take = remaining.min(step);
        let multiplier = if take == step {
            full_chunk
        } else {
            factor.pow(take)
        };
        let mut carry = 0;
        for limb in &mut limbs[..len] {
            let product = u64::from(*limb) * u64::from(multiplier) + carry;
            *limb = (product % BASE) as u32;
            carry = product / BASE;
        }
        if carry != 0 {
            limbs[len] = carry as u32;
            len += 1;
        }
        remaining -= take;
    }

    (&limbs[..len], power.min(0))
}
