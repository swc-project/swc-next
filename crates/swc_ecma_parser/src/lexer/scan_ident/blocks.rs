//! A two-block identifier cache for targets with vector byte table lookups.
//! The cache follows Yuku's lexer (MIT, see `THIRD_PARTY_NOTICES`).

#[cfg(not(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
)))]
use swc_next_simd::prelude::*;

use super::{
    KeywordSlot, TokenTag, get_keyword_type_in, is_ascii_identifier_continue,
    needs_full_identifier_scan, scan_ascii_identifier_continue,
    scan_ascii_identifier_or_keyword_slow,
};
use crate::lexer::keyword_type_of_key_in;

const BLOCK: u32 = 64;
const WINDOW_BLOCKS: usize = 8;
const WINDOW: u32 = BLOCK * WINDOW_BLOCKS as u32;
/// Sentinel block offset for an empty cache: `start.wrapping_sub(UNINITIALIZED) >= WINDOW`
/// for every valid source offset, and `UNINITIALIZED.wrapping_add(WINDOW)` is not block-aligned.
const UNINITIALIZED: u32 = u32::MAX - WINDOW;

/// Nine adjacent stop-bit masks (a 512-byte lookup window plus one 64-byte
/// lookahead block) indexed by absolute source offset. Rewinding the lexer does
/// not need to restore them: a scan outside the window reloads.
#[derive(Clone, Debug)]
pub(in crate::lexer) struct IdentifierBlocks {
    start: u32,
    ascii_clean: bool,
    tail_clean: bool,
    blocks: [u64; WINDOW_BLOCKS + 1],
}

impl IdentifierBlocks {
    #[inline(always)]
    pub(in crate::lexer) fn new(_source: &[u8]) -> Self {
        Self {
            start: UNINITIALIZED,
            ascii_clean: false,
            tail_clean: false,
            blocks: [0; WINDOW_BLOCKS + 1],
        }
    }

    #[inline(always)]
    pub(in crate::lexer) fn scan(
        &mut self,
        source: &[u8],
        start: u32,
        kw_table: &[KeywordSlot; 256],
    ) -> Option<(u32, TokenTag)> {
        let shift = start.wrapping_sub(self.start);
        if shift >= WINDOW {
            return self.scan_reloaded(source, start, kw_table);
        }
        self.scan_in_blocks(source, start, shift, kw_table)
    }

    /// Scans an identifier when `start` hits the cached window, ends within 64
    /// bytes, and has at least 12 bytes remaining for branchless keyword lookup.
    /// Returns `None` when a reload or slow path is needed (allowing callers to
    /// tail-call it so the hit path stays a leaf function).
    #[inline(always)]
    pub(in crate::lexer) fn try_scan_cached(
        &self,
        source: &[u8],
        start: u32,
        kw_table: &[KeywordSlot; 256],
    ) -> Option<Option<(u32, TokenTag)>> {
        let shift = start.wrapping_sub(self.start);
        if shift >= WINDOW {
            return None;
        }
        let idx = (shift >> 6) as usize;
        let bit = shift & 63;
        // SAFETY: `shift < WINDOW = 512`, so `idx < 8` and `idx + 1 < 9`.
        let first = unsafe { *self.blocks.get_unchecked(idx) };
        let second = unsafe { *self.blocks.get_unchecked(idx + 1) };
        let mask = (first >> bit) | ((second << (63 - bit)) << 1);
        let len = mask.trailing_zeros();
        if len == BLOCK {
            return None;
        }
        let end = start + len;
        if !self.ascii_clean {
            let start_usize = start as usize;
            if start_usize + 12 > source.len() {
                return None;
            }
            if (end as usize) < source.len()
                && needs_full_identifier_scan(unsafe { *source.get_unchecked(end as usize) })
            {
                return Some(None);
            }
        }

        // SAFETY: Either `self.ascii_clean` guarantees `start + BLOCK <= source.len()`,
        // or the `!self.ascii_clean` branch verified `start + 12 <= source.len()`.
        let bytes = unsafe { &*source.as_ptr().add(start as usize).cast::<[u8; 12]>() };
        Some(Some((end, keyword_at(bytes, len as usize, kw_table))))
    }

    #[inline(always)]
    pub(in crate::lexer) fn scan_end(&mut self, source: &[u8], start: u32) -> Option<u32> {
        let shift = start.wrapping_sub(self.start);
        if shift >= WINDOW {
            return self.scan_end_reloaded(source, start);
        }
        self.scan_end_in_blocks(source, start, shift)
    }

    #[inline(never)]
    fn scan_end_reloaded(&mut self, source: &[u8], start: u32) -> Option<u32> {
        let block = start & !(BLOCK - 1);
        let base = block as usize;
        if base + (WINDOW_BLOCKS + 1) * (BLOCK as usize) > source.len() {
            return self.scan_end_reloaded_eof(source, start, block);
        }
        self.reload_full(source, block);
        self.scan_end_in_blocks(source, start, start - block)
    }

    #[cold]
    #[inline(never)]
    fn scan_end_reloaded_eof(&mut self, source: &[u8], start: u32, block: u32) -> Option<u32> {
        self.reload_eof(source, block);
        self.scan_end_in_blocks(source, start, start - block)
    }

    #[inline(always)]
    fn scan_end_in_blocks(&self, source: &[u8], start: u32, shift: u32) -> Option<u32> {
        let idx = (shift >> 6) as usize;
        let bit = shift & 63;
        // SAFETY: `shift < WINDOW = 512`, so `idx < 8` and `idx + 1 < 9`.
        let first = unsafe { *self.blocks.get_unchecked(idx) };
        let second = unsafe { *self.blocks.get_unchecked(idx + 1) };
        let mask = (first >> bit) | ((second << (63 - bit)) << 1);
        let len = mask.trailing_zeros();
        if len == BLOCK {
            return scan_long_identifier_end(source, start);
        }
        let end = start + len;
        if !self.ascii_clean
            && source
                .get(end as usize)
                .is_some_and(|&byte| needs_full_identifier_scan(byte))
        {
            return None;
        }
        Some(end)
    }

    #[inline(always)]
    pub(in crate::lexer) fn scan_jsx_end(&mut self, source: &[u8], mut start: u32) -> Option<u32> {
        loop {
            let end = self.scan_end(source, start)?;
            if source.get(end as usize) == Some(&b'-') {
                start = end + 1;
                continue;
            }
            return Some(end);
        }
    }

    #[inline(never)]
    pub(in crate::lexer) fn scan_reloaded(
        &mut self,
        source: &[u8],
        start: u32,
        kw_table: &[KeywordSlot; 256],
    ) -> Option<(u32, TokenTag)> {
        let block = start & !(BLOCK - 1);
        let base = block as usize;
        if base + (WINDOW_BLOCKS + 1) * (BLOCK as usize) > source.len() {
            return self.scan_reloaded_eof(source, start, block, kw_table);
        }
        self.reload_full(source, block);
        self.scan_in_blocks(source, start, start - block, kw_table)
    }

    #[cold]
    #[inline(never)]
    fn scan_reloaded_eof(
        &mut self,
        source: &[u8],
        start: u32,
        block: u32,
        kw_table: &[KeywordSlot; 256],
    ) -> Option<(u32, TokenTag)> {
        self.reload_eof(source, block);
        self.scan_in_blocks(source, start, start - block, kw_table)
    }

    #[inline(always)]
    fn reload_full(&mut self, source: &[u8], block: u32) {
        let base = block as usize;
        debug_assert!(base + (WINDOW_BLOCKS + 1) * (BLOCK as usize) <= source.len());
        #[cfg(all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon"
        ))]
        {
            // SAFETY: Caller checked `base + (WINDOW_BLOCKS + 1) * 64 <= source.len()`.
            unsafe {
                use std::arch::aarch64::*;
                let mut rest_min = vdupq_n_s8(i8::MAX);
                let first_clean = if self.start.wrapping_add(WINDOW) == block {
                    self.blocks[0] = self.blocks[WINDOW_BLOCKS];
                    self.tail_clean
                } else {
                    let chunk = &*source.as_ptr().add(base).cast::<[u8; BLOCK as usize]>();
                    self.blocks[0] = identifier_mask_neon_accum(chunk, &mut rest_min);
                    true
                };
                let mut i = 1;
                while i < WINDOW_BLOCKS {
                    let offset = base + i * (BLOCK as usize);
                    let chunk = &*source.as_ptr().add(offset).cast::<[u8; BLOCK as usize]>();
                    self.blocks[i] = identifier_mask_neon_accum(chunk, &mut rest_min);
                    i += 1;
                }
                let mut tail_min = vdupq_n_s8(i8::MAX);
                let tail_offset = base + WINDOW_BLOCKS * (BLOCK as usize);
                let tail_chunk =
                    &*source.as_ptr().add(tail_offset).cast::<[u8; BLOCK as usize]>();
                self.blocks[WINDOW_BLOCKS] =
                    identifier_mask_neon_accum(tail_chunk, &mut tail_min);
                let tail_clean = vminvq_s8(tail_min) > 0;
                let rest_clean = vminvq_s8(rest_min) > 0;
                self.tail_clean = tail_clean;
                self.ascii_clean = first_clean & rest_clean & tail_clean;
            }
        }
        #[cfg(not(all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon"
        )))]
        {
            if self.start.wrapping_add(WINDOW) == block {
                self.blocks[0] = self.blocks[WINDOW_BLOCKS];
            } else {
                // SAFETY: Caller checked `base + (WINDOW_BLOCKS + 1) * 64 <= source.len()`.
                let chunk = unsafe { &*source.as_ptr().add(base).cast::<[u8; BLOCK as usize]>() };
                self.blocks[0] = identifier_mask(chunk);
            }
            let mut i = 1;
            while i <= WINDOW_BLOCKS {
                let offset = base + i * (BLOCK as usize);
                // SAFETY: Caller checked `base + (WINDOW_BLOCKS + 1) * 64 <= source.len()`.
                let chunk = unsafe { &*source.as_ptr().add(offset).cast::<[u8; BLOCK as usize]>() };
                self.blocks[i] = identifier_mask(chunk);
                i += 1;
            }
            self.tail_clean = false;
            self.ascii_clean = false;
        }
        self.start = block;
    }

    #[cold]
    #[inline(never)]
    fn reload_eof(&mut self, source: &[u8], block: u32) {
        let base = block as usize;
        self.blocks[0] = if self.start.wrapping_add(WINDOW) == block {
            self.blocks[WINDOW_BLOCKS]
        } else {
            block_at(source, base)
        };
        let mut i = 1;
        while i <= WINDOW_BLOCKS {
            self.blocks[i] = block_at(source, base + i * (BLOCK as usize));
            i += 1;
        }
        self.tail_clean = false;
        self.ascii_clean = false;
        self.start = block;
    }

    #[inline(always)]
    fn scan_in_blocks(
        &self,
        source: &[u8],
        start: u32,
        shift: u32,
        kw_table: &[KeywordSlot; 256],
    ) -> Option<(u32, TokenTag)> {
        let idx = (shift >> 6) as usize;
        let bit = shift & 63;
        // SAFETY: `shift < WINDOW = 512`, so `idx < 8` and `idx + 1 < 9`.
        let first = unsafe { *self.blocks.get_unchecked(idx) };
        let second = unsafe { *self.blocks.get_unchecked(idx + 1) };
        let mask = (first >> bit) | ((second << (63 - bit)) << 1);
        let len = mask.trailing_zeros();
        if len == BLOCK {
            return scan_long_identifier(source, start, kw_table);
        }

        let end = start + len;
        if !self.ascii_clean {
            return scan_in_blocks_unclean(source, start, end, len, kw_table);
        }
        // SAFETY: `self.ascii_clean` guarantees `start + BLOCK <= source.len()`
        // and no `\` or non-ASCII byte exists in the window.
        let bytes = unsafe { &*source.as_ptr().add(start as usize).cast::<[u8; 12]>() };
        Some((end, keyword_at(bytes, len as usize, kw_table)))
    }
}

#[cold]
#[inline(never)]
fn scan_in_blocks_unclean(
    source: &[u8],
    start: u32,
    end: u32,
    len: u32,
    kw_table: &[KeywordSlot; 256],
) -> Option<(u32, TokenTag)> {
    if source
        .get(end as usize)
        .is_some_and(|&byte| needs_full_identifier_scan(byte))
    {
        return None;
    }

    let start_usize = start as usize;
    let tag = if start_usize + 12 <= source.len() {
        // SAFETY: Checked `start_usize + 12 <= source.len()` above.
        let bytes = unsafe { &*source.as_ptr().add(start_usize).cast::<[u8; 12]>() };
        keyword_at(bytes, len as usize, kw_table)
    } else {
        get_keyword_type_in(&source[start_usize..end as usize], kw_table)
    };
    Some((end, tag))
}

#[cold]
#[inline(never)]
fn scan_long_identifier(
    source: &[u8],
    start: u32,
    kw_table: &[KeywordSlot; 256],
) -> Option<(u32, TokenTag)> {
    scan_ascii_identifier_or_keyword_slow(source, start, kw_table)
}

#[cold]
#[inline(never)]
fn scan_long_identifier_end(source: &[u8], start: u32) -> Option<u32> {
    scan_ascii_identifier_continue::<false>(source, start + 1)
}

#[inline(always)]
fn keyword_at(bytes: &[u8; 12], len: usize, kw_table: &[KeywordSlot; 256]) -> TokenTag {
    let raw_lo = u64::from_le_bytes(bytes[..8].try_into().unwrap());
    // `len` is always >= 1 (identifier start is ASCII). Every ASCII identifier
    // byte has bit 7 == 0, so bit 63 is free to encode `len > 8` directly from
    // the sign bit of `8 - len`. This avoids loading/masking bytes 8..12 on the
    // 99.9% common path.
    let low_shift = 8usize.saturating_sub(len) << 3;
    let masked = (raw_lo << low_shift) >> low_shift;
    let key = masked | ((8usize.wrapping_sub(len) as u64) & (1u64 << 63));
    keyword_type_of_key_in(key, bytes, len, kw_table)
}

#[inline(always)]
fn block_at(source: &[u8], start: usize) -> u64 {
    let Some(tail) = source.get(start..) else {
        return u64::MAX;
    };
    if let Some(block) = tail.first_chunk::<{ BLOCK as usize }>() {
        return identifier_mask(block);
    }

    identifier_tail_mask(tail)
}

#[cold]
#[inline(never)]
fn identifier_tail_mask(tail: &[u8]) -> u64 {
    let mut padded = [0; BLOCK as usize];
    padded[..tail.len()].copy_from_slice(tail);
    identifier_mask(&padded)
}

/// A high nibble chooses one class bit; a low nibble lists the classes it
/// belongs to. High nibbles with the same set of low nibbles share a class.
struct NibbleClasses {
    low: [u8; 16],
    high: [u8; 16],
}

impl NibbleClasses {
    const fn identifiers() -> Self {
        let mut tables = Self {
            low: [0; 16],
            high: [0; 16],
        };
        let mut classes = [0u16; 8];
        let mut used = 0;
        let mut high = 0;
        while high < 16 {
            let mut members = 0u16;
            let mut low = 0;
            while low < 16 {
                if is_ascii_identifier_continue((high * 16 + low) as u8) {
                    members |= 1 << low;
                }
                low += 1;
            }
            if members != 0 {
                let mut class = 0;
                while class < used && classes[class] != members {
                    class += 1;
                }
                if class == used {
                    classes[class] = members;
                    used += 1;
                }
                let bit = 1 << class;
                tables.high[high] = bit;
                let mut low = 0;
                while low < 16 {
                    if members & (1 << low) != 0 {
                        tables.low[low] |= bit;
                    }
                    low += 1;
                }
            }
            high += 1;
        }
        tables
    }
}

#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
))]
#[inline(always)]
unsafe fn identifier_mask_neon_accum(
    block: &[u8; BLOCK as usize],
    min_xor_bs: &mut std::arch::aarch64::int8x16_t,
) -> u64 {
    const CLASSES: NibbleClasses = NibbleClasses::identifiers();
    const BIT_MASK: [u8; 16] = [
        0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40,
        0x80,
    ];
    // SAFETY: Caller guarantees AArch64 NEON is enabled and `block` is 64 bytes.
    unsafe {
        use std::arch::aarch64::*;
        let low_table = vld1q_u8(CLASSES.low.as_ptr());
        let high_table = vld1q_u8(CLASSES.high.as_ptr());
        let lo_mask = vdupq_n_u8(0x0f);
        let bs = vdupq_n_u8(b'\\');
        let bits = vld1q_u8(BIT_MASK.as_ptr());
        let ptr = block.as_ptr();
        let b0 = vld1q_u8(ptr);
        let b1 = vld1q_u8(ptr.add(16));
        let b2 = vld1q_u8(ptr.add(32));
        let b3 = vld1q_u8(ptr.add(48));
        // `(byte ^ b'\\') as i8 <= 0` iff `byte == b'\\' || byte >= 0x80`.
        // Tree-reduce all 4 chunks before updating the loop accumulator to avoid
        // a long loop-carried dependency chain.
        let x0 = vreinterpretq_s8_u8(veorq_u8(b0, bs));
        let x1 = vreinterpretq_s8_u8(veorq_u8(b1, bs));
        let x2 = vreinterpretq_s8_u8(veorq_u8(b2, bs));
        let x3 = vreinterpretq_s8_u8(veorq_u8(b3, bs));
        let block_min = vminq_s8(vminq_s8(x0, x1), vminq_s8(x2, x3));
        *min_xor_bs = vminq_s8(*min_xor_bs, block_min);
        let classify = |bytes: uint8x16_t| {
            let low = vqtbl1q_u8(low_table, vandq_u8(bytes, lo_mask));
            let high = vqtbl1q_u8(high_table, vshrq_n_u8::<4>(bytes));
            vandq_u8(vtstq_u8(low, high), bits)
        };
        let m0 = classify(b0);
        let m1 = classify(b1);
        let m2 = classify(b2);
        let m3 = classify(b3);
        let p0 = vpaddq_u8(m0, m1);
        let p1 = vpaddq_u8(m2, m3);
        let p2 = vpaddq_u8(p0, p1);
        let p3 = vpaddq_u8(p2, p2);
        !vgetq_lane_u64::<0>(vreinterpretq_u64_u8(p3))
    }
}

#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
))]
#[inline(always)]
fn identifier_mask(block: &[u8; BLOCK as usize]) -> u64 {
    const CLASSES: NibbleClasses = NibbleClasses::identifiers();
    const BIT_MASK: [u8; 16] = [
        0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40,
        0x80,
    ];
    // SAFETY: AArch64 NEON is enabled by the cfg above, and `block` is 64 bytes.
    unsafe {
        use std::arch::aarch64::*;
        let low_table = vld1q_u8(CLASSES.low.as_ptr());
        let high_table = vld1q_u8(CLASSES.high.as_ptr());
        let lo_mask = vdupq_n_u8(0x0f);
        let bits = vld1q_u8(BIT_MASK.as_ptr());
        let ptr = block.as_ptr();
        let classify = |offset: usize| {
            let bytes = vld1q_u8(ptr.add(offset));
            let low = vqtbl1q_u8(low_table, vandq_u8(bytes, lo_mask));
            let high = vqtbl1q_u8(high_table, vshrq_n_u8::<4>(bytes));
            vandq_u8(vtstq_u8(low, high), bits)
        };
        let m0 = classify(0);
        let m1 = classify(16);
        let m2 = classify(32);
        let m3 = classify(48);
        let p0 = vpaddq_u8(m0, m1);
        let p1 = vpaddq_u8(m2, m3);
        let p2 = vpaddq_u8(p0, p1);
        let p3 = vpaddq_u8(p2, p2);
        !vgetq_lane_u64::<0>(vreinterpretq_u64_u8(p3))
    }
}

#[cfg(not(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
)))]
#[inline(always)]
fn identifier_mask(block: &[u8; BLOCK as usize]) -> u64 {
    const CLASSES: NibbleClasses = NibbleClasses::identifiers();

    let low_table = u8x16::from_array(CLASSES.low);
    let high_table = u8x16::from_array(CLASSES.high);
    let classify = |chunk: &[u8; 16]| {
        let bytes = u8x16::from_array(*chunk);
        let low = low_table.swizzle_dyn(bytes & u8x16::splat(0x0f));
        let high = high_table.swizzle_dyn(bytes >> 4);
        (low & high).to_array()
    };
    let (chunks, _) = block.as_chunks::<16>();
    let classes = [
        classify(&chunks[0]),
        classify(&chunks[1]),
        classify(&chunks[2]),
        classify(&chunks[3]),
    ];
    u8x64::from_slice(classes.as_flattened())
        .simd_eq(u8x64::splat(0))
        .to_bitmask()
}
