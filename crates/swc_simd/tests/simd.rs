use swc_next_simd::prelude::{SimdOrd, SimdPartialEq, SimdPartialOrd};
use swc_next_simd::{Select, Simd, mask8x16, mask8x64, u8x16, u8x64};

#[test]
fn vector_conversions() {
    let values = std::array::from_fn(|lane| lane as u8);
    assert_eq!(u8x16::from_array(values).to_array(), values);
    assert_eq!(u8x16::splat(42).to_array(), [42; 16]);
    assert_eq!(u8x16::from_slice(&values).to_array(), values);

    let source: [u8; 32] = std::array::from_fn(|lane| lane as u8);
    assert_eq!(
        u8x16::from_slice(&source[3..]).to_array(),
        std::array::from_fn(|lane| (lane + 3) as u8)
    );
}

#[test]
#[should_panic]
fn from_slice_too_short() {
    let _ = u8x16::from_slice(&[0; 15]);
}

// Follows portable-simd's masks.rs roundtrip_int_conversion test.
#[test]
fn roundtrip_int_conversion() {
    let values = [
        true, false, false, true, false, false, true, false, true, true, false, false, false,
        false, false, true,
    ];
    let mask = mask8x16::from_array(values);
    let int = mask.to_simd();
    assert_eq!(mask.to_array(), values);
    assert_eq!(
        int.to_array(),
        [-1, 0, 0, -1, 0, 0, -1, 0, -1, -1, 0, 0, 0, 0, 0, -1]
    );
    assert_eq!(mask8x16::from_simd(int).to_array(), values);

    // SAFETY: The integer vector came from a mask.
    let mask = unsafe { mask8x16::from_simd_unchecked(int) };
    assert_eq!(mask.to_array(), values);
    assert_eq!(mask8x16::splat(false).to_array(), [false; 16]);
    assert_eq!(mask8x16::splat(true).to_array(), [true; 16]);
}

#[test]
#[should_panic]
fn invalid_mask() {
    let _ = mask8x16::from_simd(Simd::splat(1));
}

// Like portable-simd's first_set test, exhaust the mask bit patterns.
// Construct through from_array because from_bitmask is outside our subset.
#[test]
fn mask_reductions() {
    for bitmask in 0..=u16::MAX {
        let values = std::array::from_fn(|lane| bitmask & (1 << lane) != 0);
        let mask = mask8x16::from_array(values);
        assert_eq!(mask.to_bitmask(), u64::from(bitmask));
        // An empty mask leaves the trailing zero count at the lane count.
        assert_eq!(
            mask.first_set(),
            (bitmask != 0).then(|| bitmask.trailing_zeros() as usize)
        );
        assert_eq!(mask.any(), bitmask != 0);
    }

    assert_eq!(mask8x64::splat(false).to_bitmask(), 0);
    assert_eq!(mask8x64::splat(true).to_bitmask(), u64::MAX);
    for bit in 0..64 {
        let mask = mask8x64::from_array(std::array::from_fn(|lane| lane == bit));
        assert_eq!(mask.to_bitmask(), 1u64 << bit);
    }

    let bits = 0x0123_4567_89ab_cdef_u64;
    let left = std::array::from_fn(|i| i as u8);
    let right = std::array::from_fn(|i| if bits & (1 << i) != 0 { left[i] } else { 255 });
    let (a, b) = (u8x64::from_array(left), u8x64::from_array(right));
    assert_eq!(a.simd_eq(b).to_bitmask(), bits);
    assert_eq!(a.simd_ne(b).to_bitmask(), !bits);
}

// Compare each lane with scalar operations, as in portable-simd's
// mask_ops_impl and ops_macros tests.
#[test]
fn mask_operations() {
    let left = std::array::from_fn(|lane| lane % 2 == 0);
    let right = std::array::from_fn(|lane| lane % 4 < 2);
    let a = mask8x16::from_array(left);
    let b = mask8x16::from_array(right);
    assert_eq!(
        (a & b).to_array(),
        std::array::from_fn(|lane| left[lane] & right[lane])
    );
    assert_eq!(
        (a | b).to_array(),
        std::array::from_fn(|lane| left[lane] | right[lane])
    );
    assert_eq!((!a).to_array(), left.map(|value| !value));

    let true_values = std::array::from_fn(|lane| lane as u8);
    let false_values = std::array::from_fn(|lane| u8::MAX - lane as u8);
    let selected = a.select(
        u8x16::from_array(true_values),
        u8x16::from_array(false_values),
    );
    assert_eq!(
        selected.to_array(),
        std::array::from_fn(|lane| if left[lane] {
            true_values[lane]
        } else {
            false_values[lane]
        })
    );

    let thirds = mask8x64::from_array(std::array::from_fn(|lane| lane % 3 == 0));
    let fifths = mask8x64::from_array(std::array::from_fn(|lane| lane % 5 == 0));
    assert_eq!(
        (thirds | fifths).to_bitmask(),
        thirds.to_bitmask() | fifths.to_bitmask()
    );
}

#[test]
fn unsigned_byte_operations() {
    for left in 0..=u8::MAX {
        for right in (0..=u8::MAX).step_by(16) {
            let values = std::array::from_fn(|lane| right + lane as u8);
            let a = u8x16::splat(left);
            let b = u8x16::from_array(values);
            assert_eq!(a.simd_eq(b).to_array(), values.map(|right| left == right));
            assert_eq!(a.simd_ne(b).to_array(), values.map(|right| left != right));
            assert_eq!(a.simd_lt(b).to_array(), values.map(|right| left < right));
            assert_eq!(a.simd_le(b).to_array(), values.map(|right| left <= right));
            assert_eq!(a.simd_gt(b).to_array(), values.map(|right| left > right));
            assert_eq!(a.simd_ge(b).to_array(), values.map(|right| left >= right));
            assert_eq!(
                (a - b).to_array(),
                values.map(|right| left.wrapping_sub(right))
            );
            assert_eq!((a | b).to_array(), values.map(|right| left | right));
            assert_eq!((a & b).to_array(), values.map(|right| left & right));
            assert_eq!(
                a.simd_min(b).to_array(),
                values.map(|right| left.min(right))
            );
        }
    }

    // `simd_min` keeps a wrapped range offset unsigned, which is how callers use it. Each lane holds
    // the byte `lo + lane`, so its offset is `lane` even when that byte wrapped past `0xff`.
    for lo in [0_u8, 0x24, 0x30, 0x61, 0xfe] {
        for hi in [lo, 0x39, 0x5a, 0x7a, 0xff] {
            if hi < lo {
                continue;
            }
            let values = std::array::from_fn(|lane| lo.wrapping_add(lane as u8));
            let bytes = u8x16::from_array(values);
            let offset = bytes - u8x16::splat(lo);
            let in_range = offset.simd_eq(offset.simd_min(u8x16::splat(hi - lo)));
            assert_eq!(
                in_range.to_array(),
                std::array::from_fn(|lane| lane as u8 <= hi - lo),
            );
        }
    }
}

#[test]
fn byte_shifts_and_swizzles() {
    let table = std::array::from_fn(|lane| 0xf0 + lane as u8);
    let vector = u8x16::from_array(table);
    for offset in 0..=u8::MAX {
        assert_eq!(
            (vector >> offset).to_array(),
            table.map(|byte| byte.wrapping_shr(u32::from(offset)))
        );

        let indices = std::array::from_fn(|lane| offset.wrapping_add(lane as u8));
        let shuffled = vector.swizzle_dyn(u8x16::from_array(indices));
        assert_eq!(
            shuffled.to_array(),
            indices.map(|i| table.get(usize::from(i)).copied().unwrap_or(0))
        );
    }
}

#[cfg(feature = "memchr")]
#[test]
fn ascii_byte_sets() {
    use swc_next_simd::memchr::AsciiByteSet;

    const SET: AsciiByteSet = AsciiByteSet::new(b"(|")
        .with_range(b'0', b'9')
        .with_bytes(b"\x7f");
    assert_eq!(SET.find(b""), None);
    assert_eq!(SET.find(b"abc3|("), Some(3));

    let mut haystack = [0xff; 34];
    for byte in 0..=u8::MAX {
        let member = byte.is_ascii_digit() || matches!(byte, b'(' | b'|' | 0x7f);
        assert_eq!(SET.contains(byte), member);
        for position in 0..haystack.len() {
            haystack[position] = byte;
            assert_eq!(SET.find(&haystack), member.then_some(position));
            haystack[position] = 0xff;
        }
    }
}

#[cfg(feature = "memchr")]
#[test]
fn byte_searches() {
    use swc_next_simd::memchr::memchr4;

    assert_eq!(memchr4(b'w', b'x', b'y', b'z', b""), None);
    assert_eq!(memchr4(b'w', b'x', b'y', b'z', b"abzyxw"), Some(2));
    assert_eq!(memchr4(b'x', b'x', b'x', b'x', b"abx"), Some(2));

    // Exercise every alignment, vector boundary, and tail position.
    let mut source = [0; 80];
    for start in 0..16 {
        for len in 0..=64 {
            let haystack = &mut source[start..start + len];
            assert_eq!(memchr4(0xfc, 0xfd, 0xfe, 0xff, haystack), None);
            for position in 0..len {
                for needle in 0xfc..=0xff {
                    haystack[position] = needle;
                    assert_eq!(memchr4(0xfc, 0xfd, 0xfe, 0xff, haystack), Some(position));
                }
                haystack[position] = 0;
            }
        }
    }
}
