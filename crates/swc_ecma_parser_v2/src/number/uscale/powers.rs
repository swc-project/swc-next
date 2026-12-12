//! Normalized powers of ten for a nonzero mantissa of at most 19 digits.

pub(super) const MIN: i32 = -342;
pub(super) const MAX: i32 = 308;
const LEN: usize = (MAX - MIN + 1) as usize;

/// Exact floor of log2(10^power) over the supported exponent range.
pub(super) const fn log2_pow10(power: i32) -> i32 {
    (power * 108_853) >> 15
}

/// Each pair represents ceil(10^p * 2^(127 - floor(log2(10^p)))) as
/// `high * 2^64 - correction`.
pub(super) static TABLE: [(u64, u64); LEN] = {
    let mut table = [(0, 0); LEN];
    fill(&mut table, 1, MAX);
    fill(&mut table, -1, MIN);
    table
};

const fn fill(table: &mut [(u64, u64); LEN], step: i32, end: i32) {
    // Keep lower and upper bounds for the normalized power with 64 extra
    // bits. Both must give the same rounded-up 128 bits for every entry.
    let mut lower = [0, 0, 1 << 63];
    let mut upper = lower;
    let mut power = 0;
    loop {
        let rounded = ceil_128(lower);
        assert!(rounded == ceil_128(upper));
        let low = rounded as u64;
        let high = (rounded >> 64) as u64 + (low != 0) as u64;
        table[(power - MIN) as usize] = (high, low.wrapping_neg());
        if power == end {
            break;
        }

        let next = power + step;
        // Scaling by 10 changes the binary exponent by three or four.
        // Cancel its factor of two before scaling the normalized bounds.
        let shift = (log2_pow10(next) - log2_pow10(power)).unsigned_abs() - 1;
        let (mul, div) = if step > 0 {
            (5, 1 << shift)
        } else {
            (1 << shift, 5)
        };
        lower = rescale(lower, mul, div, false);
        upper = rescale(upper, mul, div, true);
        power = next;
    }
}

// Limbs are least significant first. Dropping the extra limb rounds upward
// whenever any discarded bit is set.
const fn ceil_128([low, mid, high]: [u64; 3]) -> u128 {
    (((high as u128) << 64) | mid as u128) + (low != 0) as u128
}

const fn rescale(mut limbs: [u64; 3], mul: u128, div: u128, round_up: bool) -> [u64; 3] {
    // Divide first so the multiplication only needs a single carry limb.
    let mut remainder = 0;
    let mut i = limbs.len();
    while i > 0 {
        i -= 1;
        let word = (remainder << 64) | limbs[i] as u128;
        limbs[i] = (word / div) as u64;
        remainder = word % div;
    }
    let mut carry = (remainder * mul + if round_up { div - 1 } else { 0 }) / div;
    while i < limbs.len() {
        let word = limbs[i] as u128 * mul + carry;
        limbs[i] = word as u64;
        carry = word >> 64;
        i += 1;
    }
    assert!(carry == 0);
    limbs
}
