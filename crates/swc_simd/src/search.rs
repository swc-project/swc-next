//! Byte searches over long inputs with the widest SIMD level of the running CPU.
//!
//! On x86-64, [`scan`] tests the first 16 bytes inline with SSE2, which every x86-64 CPU has,
//! and continues in a function that `fearless_simd` compiles for SSE2, SSE4.2, AVX2, and
//! AVX-512 and selects at run time, so long inputs use 32-byte or 64-byte vectors without
//! build flags. AArch64 with NEON and WebAssembly with SIMD128 have no wider level, so they scan
//! inline at the level that the build target enables. Other targets select a level at run time.

use fearless_simd::{Simd, SimdBase, SimdInt, SimdMask, u8x16};

/// A vector of bytes at any width.
pub trait ByteVector<S: Simd>: SimdInt<S, Element = u8, ByteVector = Self> {}

impl<S: Simd, V: SimdInt<S, Element = u8, ByteVector = V>> ByteVector<S> for V {}

/// A set of bytes that a [`scan`] stops at, tested one vector at a time.
pub trait ByteSearch: Copy {
    /// The number of bytes after each vector that [`Self::lanes`] also reads.
    const LOOKAHEAD: usize = 0;

    /// Whether [`Self::lanes`] uses byte shuffles, which SSE2 does not have. Such a search
    /// skips the inline SSE2 vector on x86-64.
    const SHUFFLES: bool = false;

    /// The lanes of the vector at the start of `bytes` where the search stops. `bytes` holds at
    /// least `V::LEN + Self::LOOKAHEAD` bytes.
    ///
    /// Implementations must be `#[inline(always)]` so that they compile at the SIMD level of
    /// the caller.
    fn lanes<S: Simd, V: ByteVector<S>>(self, simd: S, bytes: &[u8]) -> V::Mask;
}

/// Loads the vector at the start of `bytes`.
#[inline(always)]
pub fn load<S: Simd, V: SimdBase<S, Element = u8>>(simd: S, bytes: &[u8]) -> V {
    V::from_slice(simd, &bytes[..V::LEN])
}

/// Returns the offset of the first byte of `haystack` where `search` stops, or the offset of
/// the tail that the vectors did not cover. The tail holds fewer than `16 + B::LOOKAHEAD` bytes.
///
/// Callers test the byte at the returned offset and scan the tail one byte at a time.
#[inline(always)]
pub fn scan<B: ByteSearch>(haystack: &[u8], search: B) -> usize {
    cfg_select! {
        any(
            all(target_arch = "aarch64", target_feature = "neon"),
            all(target_arch = "wasm32", target_feature = "simd128"),
        ) => {
            match scan_with(crate::native::LEVEL, haystack, search) {
                Ok(position) | Err(position) => position,
            }
        }
        target_arch = "x86_64" => {
            const WIDTH: usize = 16;

            if B::SHUFFLES {
                return scan_dispatched(haystack, search);
            }
            // Most searches stop in the first vector, which a call would cost more than.
            if haystack.len() < WIDTH + B::LOOKAHEAD {
                return 0;
            }
            let bits = search
                .lanes::<_, u8x16<_>>(crate::native::LEVEL, haystack)
                .to_bitmask();
            if bits != 0 {
                return bits.trailing_zeros() as usize;
            }
            if haystack.len() < 2 * WIDTH + B::LOOKAHEAD {
                return WIDTH;
            }
            WIDTH + scan_dispatched(&haystack[WIDTH..], search)
        }
        _ => scan_dispatched(haystack, search),
    }
}

/// [`scan`] at the widest SIMD level of the running CPU.
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
)))]
#[inline(never)]
fn scan_dispatched<B: ByteSearch>(haystack: &[u8], search: B) -> usize {
    let level = fearless_simd::Level::new();
    let (Ok(position) | Err(position)) =
        fearless_simd::dispatch!(level, simd => scan_with(simd, haystack, search));
    position
}

/// Scans native-width vectors, then 16-byte vectors. Returns `Ok` with the offset of the first
/// stop, or `Err` with the offset of the tail.
#[inline(always)]
pub(crate) fn scan_with<S: Simd, B: ByteSearch>(
    simd: S,
    haystack: &[u8],
    search: B,
) -> Result<usize, usize> {
    let position = scan_vectors::<S, S::u8s, B>(simd, haystack, 0, search)?;
    if S::u8s::LEN > 16 {
        scan_vectors::<S, u8x16<S>, B>(simd, haystack, position, search)
    } else {
        Err(position)
    }
}

#[inline(always)]
fn scan_vectors<S: Simd, V: ByteVector<S>, B: ByteSearch>(
    simd: S,
    haystack: &[u8],
    mut position: usize,
    search: B,
) -> Result<usize, usize> {
    while haystack.len() - position >= V::LEN + B::LOOKAHEAD {
        let bits = search
            .lanes::<S, V>(simd, &haystack[position..])
            .to_bitmask();
        if bits != 0 {
            return Ok(position + bits.trailing_zeros() as usize);
        }
        position += V::LEN;
    }
    Err(position)
}

/// Evaluates `$op` with `$simd` bound to the widest SIMD level of the running CPU.
///
/// Functions that `$op` calls with the level must be `#[inline(always)]`, like
/// [`ByteSearch::lanes`], so that they compile at each level. On AArch64 with NEON and
/// WebAssembly with SIMD128, `$op` runs inline at the level that the build target enables.
#[macro_export]
macro_rules! dispatch {
    ($simd:pat => $op:expr) => {
        $crate::__dispatch!($simd => $op)
    };
}

#[doc(hidden)]
#[macro_export]
#[cfg(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
))]
macro_rules! __dispatch {
    ($simd:pat => $op:expr) => {{
        let $simd = $crate::search::native_level();
        $op
    }};
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
)))]
macro_rules! __dispatch {
    ($simd:pat => $op:expr) => {
        $crate::fearless_simd::dispatch!($crate::fearless_simd::Level::new(), $simd => $op)
    };
}

/// The level that the build target enables, for [`dispatch!`].
#[doc(hidden)]
#[cfg(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
))]
#[inline(always)]
pub fn native_level() -> impl Simd {
    crate::native::LEVEL
}

/// Runs the generic function `$check` with every SIMD level that the running CPU supports.
#[cfg(test)]
macro_rules! for_each_level {
    ($check:ident) => {{
        #[cfg(target_arch = "x86_64")]
        {
            let level = fearless_simd::Level::new();
            $check(level.as_sse2().unwrap());
            if let Some(level) = level.as_sse4_2() {
                $check(level);
            }
            if let Some(level) = level.as_avx2() {
                $check(level);
            }
            if let Some(level) = level.as_avx512() {
                $check(level);
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        fearless_simd::dispatch!(fearless_simd::Level::new(), simd => $check(simd));
    }};
}

#[cfg(test)]
pub(crate) use for_each_level;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Byte(u8);

    impl ByteSearch for Byte {
        #[inline(always)]
        fn lanes<S: Simd, V: ByteVector<S>>(self, simd: S, bytes: &[u8]) -> V::Mask {
            load::<S, V>(simd, bytes).simd_eq(self.0)
        }
    }

    /// `*` followed by `/`.
    #[derive(Clone, Copy)]
    struct Pair;

    impl ByteSearch for Pair {
        const LOOKAHEAD: usize = 1;

        #[inline(always)]
        fn lanes<S: Simd, V: ByteVector<S>>(self, simd: S, bytes: &[u8]) -> V::Mask {
            load::<S, V>(simd, bytes).simd_eq(b'*') & load::<S, V>(simd, &bytes[1..]).simd_eq(b'/')
        }
    }

    /// Checks scans for `x` and for `*/` against a byte-at-a-time search, with stops in every
    /// position of the inline vector, every native width, the 16-byte step, and the tail.
    fn check(byte_scan: impl Fn(&[u8], Byte) -> usize, pair_scan: impl Fn(&[u8], Pair) -> usize) {
        let find = |haystack: &[u8], start: usize, stop: &[u8]| {
            (start..haystack.len()).find(|&position| haystack[position..].starts_with(stop))
        };
        for len in 0..200 {
            let haystack = vec![b'a'; len];
            assert_eq!(
                find(&haystack, byte_scan(&haystack, Byte(b'x')), b"x"),
                None
            );
            let haystack = vec![b'*'; len];
            assert_eq!(find(&haystack, pair_scan(&haystack, Pair), b"*/"), None);
            for position in 0..len {
                let mut haystack = vec![b'a'; len];
                haystack[position] = b'x';
                let start = byte_scan(&haystack, Byte(b'x'));
                assert_eq!(find(&haystack, start, b"x"), Some(position));

                // A `*` in the last lane of a vector needs the next vector's first byte.
                let mut haystack = vec![b'*'; len];
                haystack[position] = b'/';
                let start = pair_scan(&haystack, Pair);
                assert_eq!(find(&haystack, start, b"*/"), position.checked_sub(1));
            }
        }
    }

    fn check_level<S: Simd>(simd: S) {
        check(
            |haystack, search| match scan_with(simd, haystack, search) {
                Ok(position) | Err(position) => position,
            },
            |haystack, search| match scan_with(simd, haystack, search) {
                Ok(position) | Err(position) => position,
            },
        );
    }

    #[test]
    fn scans() {
        check(scan, scan);

        for_each_level!(check_level);
    }
}
