//! Search for individual bytes or ASCII byte classes, extending the `memchr` crate.

use fearless_simd::{Simd, SimdBase};

use crate::search::{ByteSearch, ByteVector, load, scan};

/// A set of ASCII bytes used to find delimiters in arbitrary UTF-8 or binary input.
pub struct AsciiByteSet {
    /// For each low nibble, one bit for each of the eight possible ASCII high nibbles.
    low: [u8; 16],
    scalar: [bool; 256],
}

impl AsciiByteSet {
    pub const fn new(bytes: &[u8]) -> Self {
        Self {
            low: [0; 16],
            scalar: [false; 256],
        }
        .with_bytes(bytes)
    }

    pub const fn with_bytes(mut self, bytes: &[u8]) -> Self {
        let mut i = 0;
        while i < bytes.len() {
            self = self.with_range(bytes[i], bytes[i]);
            i += 1;
        }
        self
    }

    pub const fn with_range(mut self, first: u8, last: u8) -> Self {
        assert!(first <= last && last.is_ascii());
        let mut byte = first;
        while byte <= last {
            self.low[(byte & 15) as usize] |= 1 << (byte >> 4);
            self.scalar[byte as usize] = true;
            byte += 1;
        }
        self
    }

    #[inline]
    pub const fn contains(&self, byte: u8) -> bool {
        self.scalar[byte as usize]
    }

    /// Returns the offset of the first member of this set.
    #[inline]
    pub fn find(&self, bytes: &[u8]) -> Option<usize> {
        let offset = scan(bytes, self);
        bytes[offset..]
            .iter()
            .position(|&byte| self.contains(byte))
            .map(|pos| offset + pos)
    }
}

impl ByteSearch for &AsciiByteSet {
    const SHUFFLES: bool = true;

    /// Looks up each byte's low nibble in a table of the high nibbles that the set holds with
    /// it. Non-ASCII bytes have a high nibble of 8 or more, which maps to no bit.
    #[inline(always)]
    fn lanes<S: Simd, V: ByteVector<S>>(self, simd: S, bytes: &[u8]) -> V::Mask {
        const HIGH: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0];

        let low = V::block_splat(V::Block::from_slice(simd, &self.low));
        let high = V::block_splat(V::Block::from_slice(simd, &HIGH));
        let chunk = load::<S, V>(simd, bytes);
        let classes =
            low.swizzle_dyn_within_blocks(chunk & 15) & high.swizzle_dyn_within_blocks(chunk >> 4);
        classes.simd_ne(0)
    }
}

/// Returns the byte offset of the first occurrence of any of the four needles in `haystack`.
#[inline]
pub fn memchr4(
    needle1: u8,
    needle2: u8,
    needle3: u8,
    needle4: u8,
    haystack: &[u8],
) -> Option<usize> {
    let needles = Needles([needle1, needle2, needle3, needle4]);
    let position = scan(haystack, needles);
    haystack[position..]
        .iter()
        .position(|byte| needles.0.contains(byte))
        .map(|offset| position + offset)
}

#[derive(Clone, Copy)]
struct Needles([u8; 4]);

impl ByteSearch for Needles {
    #[inline(always)]
    fn lanes<S: Simd, V: ByteVector<S>>(self, simd: S, bytes: &[u8]) -> V::Mask {
        let bytes = load::<S, V>(simd, bytes);
        let [first, second, third, fourth] = self.0;
        (bytes.simd_eq(first) | bytes.simd_eq(second))
            | (bytes.simd_eq(third) | bytes.simd_eq(fourth))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: AsciiByteSet = AsciiByteSet::new(b"()<>\\&|\x7f").with_range(0, b' ');

    /// Places every byte at positions in each vector width and in the tail.
    fn check_set<S: Simd>(simd: S) {
        for byte in 0..=u8::MAX {
            for position in [0, 15, 16, 31, 32, 63, 64, 80, 127, 140] {
                let mut haystack = [b'a'; 144];
                haystack[position] = byte;
                let (Ok(start) | Err(start)) = crate::search::scan_with(simd, &haystack, &SET);
                let found = (start..haystack.len()).find(|&index| SET.contains(haystack[index]));
                assert_eq!(found, SET.contains(byte).then_some(position), "{byte:#04x}");
            }
        }
    }

    #[test]
    fn ascii_byte_sets_at_every_level() {
        crate::search::for_each_level!(check_set);
    }
}
