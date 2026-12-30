//! Identifier mangling for local (and optional top-level) bindings.
//!
//! Assigns the shortest names to the most frequently used bindings using
//! character frequencies from the rest of the file, reusing names in inner
//! scopes that do not reference outer bindings. Top-level names of a script
//! stay intact unless `MangleOptions::top_level` is enabled. A local export
//! specifier can change its local name while keeping the public name.
//!
//! ```js
//! // Before
//! function sum(first, second) {
//!   const total = first + second;
//!   return total;
//! }
//!
//! // After
//! function sum(t, n) {
//!   return t + n;
//! }
//! ```

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    AssignmentOperator, Ast, AstNode, AstUtf8, AstWtf8, BindingIdentifier, ClassType,
    ExportSpecifier, Expr, ExprData, FunctionType, GetSpan, IdentifierReference, ModuleExportName,
    ModuleExportNameData, NodeId, NodeKind, NodeKindData, ScopeId, SourceType, SymbolId,
};
use swc_next_ecma_semantic::{
    Reference, ReferenceSpace, Semantic, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use crate::{MangleOptions, compress::skip_parentheses, dynamic::DynamicScopes, id_set::IdSet};

/// Sentinel for a node or symbol that keeps its name, and for an empty list.
const KEPT: u32 = u32::MAX;
/// High-bit tag on `OwnSymbol::tagged_id` for `SymbolFlags::FUNCTION_EXPRESSION`.
const LAST_FLAG: u32 = 1 << 31;
/// Tag on `OwnSymbol::tagged_id` for functions that may have an Annex B target.
const ANNEX_B_FLAG: u32 = 1 << 30;
/// Bitmask for the raw `SymbolId` index in `OwnSymbol::tagged_id`.
const ID_MASK: u32 = ANNEX_B_FLAG - 1;

/// Bitmask for the `own_symbols` list head stored in `scope_meta`.
const SYM_HEAD_MASK: u32 = (1 << 26) - 1;
/// Sentinel head meaning a scope has no own symbols and is inactive.
const NO_SYM: u32 = SYM_HEAD_MASK;
/// Sentinel head meaning a scope has no own symbols, but is an active Annex B
/// hoist target whose enclosing references must still be tracked.
const ANNEX_B_EMPTY: u32 = SYM_HEAD_MASK - 1;

/// Per-scope flags packed into the high 6 bits of `scope_meta`.
/// Marks scopes where every binding keeps its name (dynamic lookup or non-top-level program).
const SCOPE_KEEP_ALL: u32 = 1 << 26;
/// Marks program scopes when `top_level` is enabled (only `EXPORTED` bindings are kept).
const SCOPE_PROGRAM_TOP: u32 = 1 << 27;
const SCOPE_HOIST_TARGET: u32 = 1 << 28;
/// Before the shortcut pass, marks `ScopeKind::FunctionBody`; after the
/// shortcut pass, marks scopes that must not shadow their parent's parameters.
const SCOPE_FUNCTION_BODY: u32 = 1 << 29;
const SCOPE_SEPARATES_PARAMS: u32 = 1 << 29;
const SCOPE_BLOCK: u32 = 1 << 30;
const SCOPE_HAS_CATCH_VAR: u32 = 1 << 31;

/// New names for the binding and reference nodes of mangled symbols.
#[derive(Default)]
pub(crate) struct Renames {
    /// Slot of each symbol, or `KEPT`.
    slots: Vec<u32>,
    /// Interned name of each slot.
    pub(crate) names: Vec<AstUtf8>,
    /// Local export specifiers and the bindings they reference.
    exports: Vec<(ExportSpecifier, SymbolId)>,
}

/// Words that cannot name a binding, and names whose bindings behave
/// differently.
const RESERVED: &str = "do if in for let new try var case else enum eval null this true void \
    with await break catch class const false super throw while yield delete export import \
    public return static switch typeof default extends finally package private continue \
    debugger function arguments interface protected implements instanceof";

/// The characters that can start a name, in default order.
const FIRST: &[u8; 54] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_";
/// The characters that can continue a name, in default order.
const REST: &[u8; 64] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_0123456789";

/// The characters of generated names, ordered so that frequent names use the
/// characters that the rest of the output uses most. Output with fewer
/// distinct characters compresses better.
struct Alphabet {
    first: [u8; 54],
    rest: [u8; 64],
}

impl Alphabet {
    /// Fixed alphabet in default character order (`a`, `b`, `c`, ...).
    const DEFAULT: Self = Self {
        first: *FIRST,
        rest: *REST,
    };

    /// Orders the characters by `scores` (aligned with `REST`), most frequent
    /// first. Ties keep the default order.
    fn from_rest_scores(scores: &[i64; 64]) -> Self {
        let mut order: [u8; 64] = std::array::from_fn(|index| index as u8);
        // Insertion sort is stable, so equal scores preserve the initial
        // ascending default order across all `i64` values without extra sort
        // instantiations.
        for i in 1..64 {
            let idx = order[i];
            let score = scores[usize::from(idx)];
            let mut j = i;
            while j > 0 && scores[usize::from(order[j - 1])] < score {
                order[j] = order[j - 1];
                j -= 1;
            }
            order[j] = idx;
        }
        let mut rest = [0u8; 64];
        let mut first = [0u8; 54];
        let mut first_len = 0usize;
        for (dst, index) in rest.iter_mut().zip(order) {
            let byte = REST[usize::from(index)];
            *dst = byte;
            if index < 54 {
                first[first_len] = byte;
                first_len += 1;
            }
        }
        debug_assert_eq!(first_len, 54);
        Self { first, rest }
    }

    /// Orders the characters by `frequencies`, most frequent first. Ties keep
    /// the default order.
    #[cfg(test)]
    fn new(frequencies: &[i64; 256]) -> Self {
        let scores = std::array::from_fn(|index| frequencies[usize::from(REST[index])]);
        Self::from_rest_scores(&scores)
    }

    /// Computes character frequency scores for small sources (`len < SAMPLE_BLOCK`).
    #[inline]
    fn rest_scores_small(source: &[u8], renamed_chars: &[i64; 256]) -> [i64; 64] {
        debug_assert!(source.len() < SAMPLE_BLOCK);
        let mut scores = [0i64; 64];
        if source.len() < 256 {
            let mut table = [0u8; 128];
            for &byte in source {
                table[usize::from(byte.min(127))] += 1;
            }
            for (score, &byte) in scores.iter_mut().zip(REST) {
                let index = usize::from(byte);
                *score = i64::from(table[index]) - renamed_chars[index];
            }
            return scores;
        }
        let mut table = [0u16; 256];
        let (chunks, remainder) = source.as_chunks::<8>();
        for &chunk in chunks {
            let w = u64::from_le_bytes(chunk);
            table[(w as u8) as usize] += 1;
            table[((w >> 8) as u8) as usize] += 1;
            table[((w >> 16) as u8) as usize] += 1;
            table[((w >> 24) as u8) as usize] += 1;
            table[((w >> 32) as u8) as usize] += 1;
            table[((w >> 40) as u8) as usize] += 1;
            table[((w >> 48) as u8) as usize] += 1;
            table[((w >> 56) as u8) as usize] += 1;
        }
        for &byte in remainder {
            table[usize::from(byte)] += 1;
        }
        for (score, &byte) in scores.iter_mut().zip(REST) {
            let index = usize::from(byte);
            *score = i64::from(table[index]) - renamed_chars[index];
        }
        scores
    }

    /// Computes character frequency scores for medium sources
    /// (`SAMPLE_BLOCK <= len < 32 KiB`), where `stride == 1`.
    #[inline(never)]
    fn rest_scores_medium(source: &[u8], renamed_chars: &[i64; 256]) -> [i64; 64] {
        // Four independent tables unrolled 8-way stay within 4 KB while
        // avoiding repeated-byte store-to-load stalls on medium inputs.
        let mut t0 = [0u32; 256];
        let mut t1 = [0u32; 256];
        let mut t2 = [0u32; 256];
        let mut t3 = [0u32; 256];
        let (chunks, remainder) = source.as_chunks::<8>();
        for &chunk in chunks {
            let w = u64::from_le_bytes(chunk);
            t0[(w as u8) as usize] += 1;
            t1[((w >> 8) as u8) as usize] += 1;
            t2[((w >> 16) as u8) as usize] += 1;
            t3[((w >> 24) as u8) as usize] += 1;
            t0[((w >> 32) as u8) as usize] += 1;
            t1[((w >> 40) as u8) as usize] += 1;
            t2[((w >> 48) as u8) as usize] += 1;
            t3[((w >> 56) as u8) as usize] += 1;
        }
        for &byte in remainder {
            t0[usize::from(byte)] += 1;
        }
        let mut scores = [0i64; 64];
        for (score, &byte) in scores.iter_mut().zip(REST) {
            let index = usize::from(byte);
            let count = i64::from(t0[index])
                + i64::from(t1[index])
                + i64::from(t2[index])
                + i64::from(t3[index]);
            *score = count - renamed_chars[index];
        }
        scores
    }

    /// Computes character frequency scores for large sources (`len >= 32 KiB`).
    #[inline(never)]
    fn rest_scores_large(source: &[u8], renamed_chars: &[i64; 256]) -> [i64; 64] {
        #[inline(never)]
        fn flush_pair_1(t0: &[u16; 32768], lo_acc: &mut [u32; 128], hi_acc: &mut [u32; 128]) {
            for (hi, hi_dst) in hi_acc.iter_mut().enumerate() {
                let row = &t0[hi * 256..hi * 256 + 128];
                let mut sum = 0u32;
                for (lo_dst, &cnt) in lo_acc.iter_mut().zip(row) {
                    let v = u32::from(cnt);
                    sum += v;
                    *lo_dst += v;
                }
                *hi_dst += sum;
            }
        }

        #[inline(never)]
        fn flush_pair_interleaved(
            t: &mut [u16; 32768],
            lo_acc: &mut [u32; 128],
            hi_acc: &mut [u32; 128],
            clear: bool,
        ) {
            if clear {
                for (hi, hi_dst) in hi_acc.iter_mut().enumerate() {
                    let row = &mut t[hi * 256..hi * 256 + 256];
                    let (r0, r1) = row.split_at_mut(128);
                    let mut sum = 0u32;
                    for (lo_dst, (c0, c1)) in
                        lo_acc.iter_mut().zip(r0.iter_mut().zip(r1.iter_mut()))
                    {
                        let v = u32::from(*c0) + u32::from(*c1);
                        *c0 = 0;
                        *c1 = 0;
                        sum += v;
                        *lo_dst += v;
                    }
                    *hi_dst += sum;
                }
            } else {
                for (hi, hi_dst) in hi_acc.iter_mut().enumerate() {
                    let row = &t[hi * 256..hi * 256 + 256];
                    let (r0, r1) = row.split_at(128);
                    let mut sum = 0u32;
                    for (lo_dst, (&c0, &c1)) in lo_acc.iter_mut().zip(r0.iter().zip(r1.iter())) {
                        let v = u32::from(c0) + u32::from(c1);
                        sum += v;
                        *lo_dst += v;
                    }
                    *hi_dst += sum;
                }
            }
        }

        #[cold]
        #[inline(never)]
        fn count_non_ascii_chunk(chunk: [u8; 8], lo_acc: &mut [u32; 128]) {
            for b in chunk {
                if b < 128 {
                    lo_acc[usize::from(b)] += 1;
                }
            }
        }

        #[inline(always)]
        fn count_pairs_interleaved(bytes: &[u8], t: &mut [u16; 32768], lo_acc: &mut [u32; 128]) {
            let (chunks, remainder) = bytes.as_chunks::<8>();
            for &chunk in chunks {
                let w = u64::from_le_bytes(chunk);
                if (w & 0x8080_8080_8080_8080) == 0 {
                    t[(w as usize) & 0x7fff] += 1;
                    t[(((w >> 16) as usize) & 0x7fff) | 0x80] += 1;
                    t[((w >> 32) as usize) & 0x7fff] += 1;
                    t[(((w >> 48) as usize) & 0x7fff) | 0x80] += 1;
                } else {
                    count_non_ascii_chunk(chunk, lo_acc);
                }
            }
            for &byte in remainder {
                if byte < 128 {
                    lo_acc[usize::from(byte)] += 1;
                }
            }
        }

        let blocks = source.len().div_ceil(SAMPLE_BLOCK);
        let stride = blocks.div_ceil(SAMPLE_BLOCKS).max(1);
        let stride_i64 = stride as i64;
        let mut lo_acc = [0u32; 128];
        let mut hi_acc = [0u32; 128];

        // Count 2-byte ASCII pairs into a single 64 KiB `u16` table (4 loads +
        // 4 stores per 8 bytes instead of 8 + 8). Because every ASCII low byte
        // has bit 7 == 0, `idx = (hi << 8) | lo` leaves indices with bit 7 == 1
        // unused; interleaving a second lane at `idx | 0x80` doubles batch size
        // to 262,128 bytes and avoids store-to-load stalls within 64 KiB.
        let mut buf = vec![0u16; 32768];
        let t: &mut [u16; 32768] = (&mut buf[..]).try_into().unwrap();
        if stride == 1 && source.len() <= 131_064 {
            let (chunks, remainder) = source.as_chunks::<8>();
            for &chunk in chunks {
                let w = u64::from_le_bytes(chunk);
                if (w & 0x8080_8080_8080_8080) == 0 {
                    t[(w as usize) & 0x7fff] += 1;
                    t[((w >> 16) as usize) & 0x7fff] += 1;
                    t[((w >> 32) as usize) & 0x7fff] += 1;
                    t[((w >> 48) as usize) & 0x7fff] += 1;
                } else {
                    count_non_ascii_chunk(chunk, &mut lo_acc);
                }
            }
            for &byte in remainder {
                if byte < 128 {
                    lo_acc[usize::from(byte)] += 1;
                }
            }
            flush_pair_1(t, &mut lo_acc, &mut hi_acc);
        } else if stride == 1 {
            const BATCH_BYTES: usize = 262_128;
            let total_batches = source.len().div_ceil(BATCH_BYTES);
            for (bi, batch) in source.chunks(BATCH_BYTES).enumerate() {
                count_pairs_interleaved(batch, t, &mut lo_acc);
                flush_pair_interleaved(t, &mut lo_acc, &mut hi_acc, bi + 1 < total_batches);
            }
        } else {
            const BLOCKS_PER_BATCH: usize = 262_128 / SAMPLE_BLOCK;
            let mut blocks_in_batch = 0usize;
            for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                if blocks_in_batch == BLOCKS_PER_BATCH {
                    flush_pair_interleaved(t, &mut lo_acc, &mut hi_acc, true);
                    blocks_in_batch = 0;
                }
                count_pairs_interleaved(block, t, &mut lo_acc);
                blocks_in_batch += 1;
            }
            if blocks_in_batch > 0 {
                flush_pair_interleaved(t, &mut lo_acc, &mut hi_acc, false);
            }
        }
        let mut scores = [0i64; 64];
        for (score, &byte) in scores.iter_mut().zip(REST) {
            let index = usize::from(byte);
            let count = i64::from(lo_acc[index]) + i64::from(hi_acc[index]);
            *score = count * stride_i64 - renamed_chars[index];
        }
        scores
    }

    /// Estimates how often each name character occurs in the output from the
    /// source text without the names of mangled symbols (`renamed_chars`), and
    /// builds the alphabet ordered by frequency.
    fn from_source(ast: &Ast<'_>, renamed_chars: &[i64; 256]) -> Self {
        Self::from_bytes(ast.source().as_bytes(), renamed_chars)
    }

    fn from_bytes(source: &[u8], renamed_chars: &[i64; 256]) -> Self {
        let scores = if source.len() < SAMPLE_BLOCK {
            Self::rest_scores_small(source, renamed_chars)
        } else if source.len() < 32 * 1024 {
            Self::rest_scores_medium(source, renamed_chars)
        } else {
            Self::rest_scores_large(source, renamed_chars)
        };
        Self::from_rest_scores(&scores)
    }

    /// Writes the `index`th name in order of length into `buf` and returns the
    /// written ASCII bytes. The first character varies fastest.
    #[inline]
    fn write_name<'a>(&self, mut index: usize, buf: &'a mut [u8; 16]) -> &'a [u8] {
        buf[0] = self.first[index % self.first.len()];
        index /= self.first.len();
        let mut len = 1;
        while index > 0 {
            index -= 1;
            buf[len] = self.rest[index % self.rest.len()];
            index /= self.rest.len();
            len += 1;
        }
        &buf[..len]
    }

    /// Returns the `index`th name in order of length. The first character
    /// varies fastest.
    fn name(&self, index: usize) -> String {
        let mut buf = [0u8; 16];
        let bytes = self.write_name(index, &mut buf);
        std::str::from_utf8(bytes)
            .expect("generated names are ASCII")
            .to_owned()
    }
}

/// Returns the `index`th name in order of length, with the characters in
/// default order. The first character varies fastest.
pub(crate) fn name(index: usize) -> String {
    Alphabet::DEFAULT.name(index)
}

/// The size of a block of source text sampled for character frequencies.
const SAMPLE_BLOCK: usize = 4096;
/// The number of sampled blocks above which blocks are skipped.
const SAMPLE_BLOCKS: usize = 256;

/// Number of packed 2- and 3-byte reserved names stored inline before spilling
/// to a hash set.
const RESERVED_INLINE_CAP: usize = 8;

/// Reserved names that mangling must not generate.
///
/// Generated names are ASCII and almost always 1..=3 bytes long (there are
/// 54 + 54*64 + 54*64*64 = 224,694 names of length <= 3), so names longer
/// than 3 bytes are only collected lazily if generation ever reaches length 4.
struct Reserved<'a> {
    /// Bit `b` is set when the 1-byte ASCII name `[b]` is reserved.
    one_byte: u128,
    /// Small inline set of packed 2- and 3-byte ASCII names.
    short_inline: [u32; RESERVED_INLINE_CAP],
    /// Number of valid entries in `short_inline`, or `u8::MAX` once spilled to
    /// `short_overflow`.
    short_len: u8,
    /// Spillover set for packed 2-byte (`b0 | (b1 << 8)`) and 3-byte
    /// (`(1 << 24) | b0 | (b1 << 8) | (b2 << 16)`) ASCII names when more than
    /// `RESERVED_INLINE_CAP` distinct short names are reserved.
    short_overflow: FxHashSet<u32>,
    /// Names of length >= 4, populated lazily on first query of length >= 4.
    long: Option<FxHashSet<&'a [u8]>>,
}

impl Default for Reserved<'_> {
    #[inline]
    fn default() -> Self {
        Self {
            one_byte: 0,
            short_inline: [0; RESERVED_INLINE_CAP],
            short_len: 0,
            short_overflow: FxHashSet::default(),
            long: None,
        }
    }
}

impl<'a> Reserved<'a> {
    #[inline]
    fn insert_packed(&mut self, packed: u32) {
        let len = self.short_len as usize;
        if len <= RESERVED_INLINE_CAP {
            let slice = &self.short_inline[..len];
            if slice.contains(&packed) {
                return;
            }
            if len < RESERVED_INLINE_CAP {
                self.short_inline[len] = packed;
                self.short_len = (len + 1) as u8;
                return;
            }
            self.spill_short(packed);
        } else {
            self.short_overflow.insert(packed);
        }
    }

    #[cold]
    #[inline(never)]
    fn spill_short(&mut self, packed: u32) {
        self.short_overflow.reserve(RESERVED_INLINE_CAP + 1);
        for &entry in &self.short_inline {
            self.short_overflow.insert(entry);
        }
        self.short_overflow.insert(packed);
        self.short_len = u8::MAX;
    }

    #[inline]
    fn contains_packed(&self, packed: u32) -> bool {
        let len = self.short_len as usize;
        if len == 0 {
            return false;
        }
        if len <= RESERVED_INLINE_CAP {
            self.short_inline[..len].contains(&packed)
        } else {
            self.short_overflow.contains(&packed)
        }
    }

    #[inline]
    fn insert_short(&mut self, name: &[u8]) {
        match *name {
            [b0] if b0 < 128 => {
                self.one_byte |= 1u128 << b0;
            }
            [b0, b1] if (b0 | b1) < 128 => {
                self.insert_packed(u32::from(b0) | (u32::from(b1) << 8));
            }
            [b0, b1, b2] if (b0 | b1 | b2) < 128 => {
                self.insert_packed(
                    (1u32 << 24) | u32::from(b0) | (u32::from(b1) << 8) | (u32::from(b2) << 16),
                );
            }
            _ => {}
        }
    }

    #[inline]
    fn contains_1(&self, b0: u8) -> bool {
        (self.one_byte & (1u128 << b0)) != 0
    }

    #[inline]
    fn contains_2(&self, b0: u8, b1: u8) -> bool {
        matches!([b0, b1], [b'd', b'o'] | [b'i', b'f'] | [b'i', b'n'])
            || self.contains_packed(u32::from(b0) | (u32::from(b1) << 8))
    }

    #[inline]
    fn contains_3(&self, b0: u8, b1: u8, b2: u8) -> bool {
        matches!(
            [b0, b1, b2],
            [b'f', b'o', b'r']
                | [b'l', b'e', b't']
                | [b'n', b'e', b'w']
                | [b't', b'r', b'y']
                | [b'v', b'a', b'r']
        ) || self.contains_packed(
            (1u32 << 24) | u32::from(b0) | (u32::from(b1) << 8) | (u32::from(b2) << 16),
        )
    }

    #[cold]
    #[inline(never)]
    fn contains_long(
        &mut self,
        name: &[u8],
        ast: &'a Ast<'_>,
        semantic: &Semantic<'_>,
        options: &'a MangleOptions,
        slots: &[u32],
    ) -> bool {
        let long = self.long.get_or_insert_with(|| {
            let mut set: FxHashSet<&'a [u8]> = RESERVED
                .split_ascii_whitespace()
                .chain(options.reserved.iter().map(String::as_str))
                .map(str::as_bytes)
                .filter(|name| name.len() >= 4)
                .collect();
            for entry in semantic.iter_references() {
                if entry.reference.symbol.is_none() {
                    let name = semantic.reference_names()[entry.id];
                    if name.len() >= 4 {
                        set.insert(ast.get_utf8(name).as_bytes());
                    }
                }
            }
            for (id, &name) in semantic.symbol_names().iter_enumerated() {
                if slots[id.index()] == KEPT && name.len() >= 4 {
                    set.insert(ast.get_wtf8(name).as_bytes());
                }
            }
            set
        });
        long.contains(name)
    }
}

/// Compact 1-based scope index (`0` is `NONE`, `1..=scope_count` map to
/// `ScopeId(0..scope_count)`). Uses `u16` when `< u16::MAX` scopes exist,
/// falling back to `u32` for giant files.
trait ScopeIdx: Copy + Eq + Ord {
    const NONE: Self;
    fn from_usize(v: usize) -> Self;
    fn to_usize(self) -> usize;
    fn wrapping_sub(self, other: Self) -> Self;
}

impl ScopeIdx for u16 {
    const NONE: Self = 0;
    #[inline(always)]
    fn from_usize(v: usize) -> Self {
        v as u16
    }
    #[inline(always)]
    fn to_usize(self) -> usize {
        self as usize
    }
    #[inline(always)]
    fn wrapping_sub(self, other: Self) -> Self {
        u16::wrapping_sub(self, other)
    }
}

impl ScopeIdx for u32 {
    const NONE: Self = 0;
    #[inline(always)]
    fn from_usize(v: usize) -> Self {
        v as u32
    }
    #[inline(always)]
    fn to_usize(self) -> usize {
        self as usize
    }
    #[inline(always)]
    fn wrapping_sub(self, other: Self) -> Self {
        u32::wrapping_sub(self, other)
    }
}

/// Hot per-scope state touched during the reference pass (`8` bytes for `u16`
/// scope indices, fitting 8 scopes per cache line).
#[derive(Clone, Copy)]
struct ScopeHot<I: ScopeIdx> {
    parent: I,
    /// `end - id` in DFS pre-order so `cur <= last && last < end` compiles to
    /// a single unsigned comparison `last.wrapping_sub(cur) < subtree_len`.
    subtree_len: I,
    enclosing_head: u32,
}

/// Per-symbol occurrence tracking for the `u32` giant-file fallback.
#[derive(Clone, Copy)]
struct SymMark32 {
    last_scope: u32,
    home: u32,
}

#[derive(Clone, Copy)]
struct OwnSymbol {
    /// `id.index() | LAST_FLAG (if function expression) | ANNEX_B_FLAG`.
    tagged_id: u32,
    count: u32,
    prev: u32,
}

#[derive(Clone, Copy)]
struct EnclosingPair<I: ScopeIdx> {
    symbol_idx: u32,
    scope: I,
}

impl Renames {
    /// Plans names for the symbols of `semantic` that only local code can see.
    ///
    /// Symbols that dynamic name lookup can see keep their names.
    pub(crate) fn build(
        ast: &mut Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        options: &MangleOptions,
        alias_reads: Vec<(ScopeId, SymbolId)>,
    ) -> Self {
        let scope_cap = semantic.scope_count();
        let sym_count = semantic.symbol_count();
        let mut kept = named_bindings(ast, semantic, options);
        let exports = local_exports(ast, semantic, &mut kept);
        let mut renames = if scope_cap < 16
            && kept.is_empty()
            && sym_count <= 16
            && ast.source().len() < SAMPLE_BLOCK
            && options.reserved.is_empty()
            && !options.keep_fn_names
            && !options.keep_class_names
            && dynamic.is_empty()
            && !ast.is_ts()
            && semantic.jsx_usages().is_empty()
            && semantic
                .iter_references()
                .size_hint()
                .1
                .unwrap_or(usize::MAX)
                < 4096
            && let Some(renames) = try_build_tiny(ast, semantic, options, scope_cap, sym_count)
        {
            renames
        } else {
            Self::build_full(
                ast,
                semantic,
                dynamic,
                options,
                scope_cap,
                alias_reads,
                &kept,
            )
        };
        renames.exports = exports;
        renames
    }

    #[inline(never)]
    fn build_full(
        ast: &mut Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        options: &MangleOptions,
        scope_cap: usize,
        alias_reads: Vec<(ScopeId, SymbolId)>,
        kept: &IdSet<SymbolId>,
    ) -> Self {
        let program = ast.root_program().node_id();
        let mut reserved = Reserved::default();
        for name in &options.reserved {
            reserved.insert_short(name.as_bytes());
        }

        let char_freq = options.char_freq;
        let is_ts = ast.is_ts();
        let mut renamed_chars = [0i64; 256];

        let (slots, frequencies) =
            if scope_cap < u16::MAX as usize && semantic.symbol_count() < ANNEX_B_EMPTY as usize {
                collect_and_assign_u16(
                    ast,
                    semantic,
                    dynamic,
                    options,
                    program,
                    kept,
                    alias_reads,
                    scope_cap,
                    is_ts,
                    char_freq,
                    &mut reserved,
                    &mut renamed_chars,
                )
            } else {
                collect_and_assign_u32(
                    ast,
                    semantic,
                    dynamic,
                    options,
                    program,
                    kept,
                    alias_reads,
                    scope_cap,
                    &mut reserved,
                    &mut renamed_chars,
                )
            };

        let slot_count = frequencies.len();
        if slot_count == 0 {
            return Self::default();
        }

        // Fast path for tiny inputs that only need a handful of 1-byte names
        // and have a small source: avoid sorting all 64 characters of `Alphabet`.
        let one_byte_reserved = reserved.one_byte.count_ones() as usize;
        let source_bytes = ast.source().as_bytes();
        if slot_count <= 8
            && slot_count + one_byte_reserved <= FIRST.len()
            && (!char_freq || source_bytes.len() < SAMPLE_BLOCK)
        {
            let mut generated = Vec::with_capacity(slot_count);
            if char_freq {
                let scores = Alphabet::rest_scores_small(source_bytes, &renamed_chars);
                let mut used_mask = 0u64;
                while generated.len() < slot_count {
                    let mut best_idx = 0usize;
                    let mut best_score = i64::MIN;
                    for (i, &score) in scores[..54].iter().enumerate() {
                        if (used_mask & (1u64 << i)) == 0 && score > best_score {
                            best_score = score;
                            best_idx = i;
                        }
                    }
                    used_mask |= 1u64 << best_idx;
                    let b0 = FIRST[best_idx];
                    if !reserved.contains_1(b0) {
                        let buf = [b0];
                        let name = std::str::from_utf8(&buf).expect("generated names are ASCII");
                        generated.push(ast.add_utf8(name));
                    }
                }
            } else {
                for &b0 in FIRST {
                    if !reserved.contains_1(b0) {
                        let buf = [b0];
                        let name = std::str::from_utf8(&buf).expect("generated names are ASCII");
                        generated.push(ast.add_utf8(name));
                        if generated.len() == slot_count {
                            break;
                        }
                    }
                }
            }
            return Self {
                slots,
                names: generated,
                exports: Vec::new(),
            };
        }

        let alphabet = if char_freq {
            Alphabet::from_source(ast, &renamed_chars)
        } else {
            Alphabet::DEFAULT
        };

        // Generate and intern 1..=3-byte names directly without borrowing `ast`
        // into `reserved`, tracking exact length-group boundaries along the way.
        let mut generated = Vec::with_capacity(slot_count);
        let mut group_ends = [0usize; 4];
        let mut group_count = 0usize;
        'gen_short: {
            for &b0 in &alphabet.first {
                if !reserved.contains_1(b0) {
                    let buf = [b0];
                    let name = std::str::from_utf8(&buf).expect("generated names are ASCII");
                    generated.push(ast.add_utf8(name));
                    if generated.len() == slot_count {
                        group_ends[group_count] = generated.len();
                        group_count += 1;
                        break 'gen_short;
                    }
                }
            }
            if !generated.is_empty() {
                group_ends[group_count] = generated.len();
                group_count += 1;
            }

            let len2_start = generated.len();
            for &b1 in &alphabet.rest {
                for &b0 in &alphabet.first {
                    if !reserved.contains_2(b0, b1) {
                        let buf = [b0, b1];
                        let name = std::str::from_utf8(&buf).expect("generated names are ASCII");
                        generated.push(ast.add_utf8(name));
                        if generated.len() == slot_count {
                            group_ends[group_count] = generated.len();
                            group_count += 1;
                            break 'gen_short;
                        }
                    }
                }
            }
            if generated.len() > len2_start {
                group_ends[group_count] = generated.len();
                group_count += 1;
            }

            let len3_start = generated.len();
            for &b2 in &alphabet.rest {
                for &b1 in &alphabet.rest {
                    for &b0 in &alphabet.first {
                        if !reserved.contains_3(b0, b1, b2) {
                            let buf = [b0, b1, b2];
                            let name =
                                std::str::from_utf8(&buf).expect("generated names are ASCII");
                            generated.push(ast.add_utf8(name));
                            if generated.len() == slot_count {
                                group_ends[group_count] = generated.len();
                                group_count += 1;
                                break 'gen_short;
                            }
                        }
                    }
                }
            }
            if generated.len() > len3_start {
                group_ends[group_count] = generated.len();
                group_count += 1;
            }
        }

        if generated.len() < slot_count {
            let remaining = slot_count - generated.len();
            let mut generated_bytes = Vec::with_capacity(remaining * 4);
            let mut generated_ends = Vec::with_capacity(remaining);
            let mut buf = [0u8; 16];
            let mut index = 54 + 54 * 64 + 54 * 64 * 64;
            while generated_ends.len() < remaining {
                let candidate = alphabet.write_name(index, &mut buf);
                index += 1;
                if !reserved.contains_long(candidate, ast, semantic, options, &slots) {
                    generated_bytes.extend_from_slice(candidate);
                    generated_ends.push(generated_bytes.len() as u32);
                }
            }
            drop(reserved);
            let mut offset = 0usize;
            for end in generated_ends {
                let end = end as usize;
                let name = std::str::from_utf8(&generated_bytes[offset..end])
                    .expect("generated names are ASCII");
                generated.push(ast.add_utf8(name));
                offset = end;
            }
        } else {
            drop(reserved);
        }

        // The most frequently used slots get the shortest names. Names of the
        // same length go to slots in slot order, so that the symbols at the
        // same position in different scopes, such as the first parameters,
        // share a name, which compresses better.
        let names = if generated[0].len() == generated[slot_count - 1].len() {
            generated
        } else if group_count <= 3 && group_ends[group_count - 1] == slot_count {
            // O(N) selection into the 2 or 3 length groups using packed
            // `(descending frequency, ascending slot)` keys (no indirect loads
            // during partitioning), then one linear pass over `0..slot_count`
            // to assign names in ascending slot order without sorting any group.
            let mut order: Vec<u64> = frequencies
                .iter()
                .enumerate()
                .map(|(slot, &freq)| (u64::from(!freq) << 32) | (slot as u64))
                .collect();
            let mut group_of = vec![(group_count - 1) as u8; slot_count];
            let mut cursors = [0usize; 3];
            let mut start = 0usize;
            for g in 0..group_count - 1 {
                let end = group_ends[g];
                cursors[g] = start;
                let k = end - start;
                order[start..].select_nth_unstable(k - 1);
                for &key in &order[start..end] {
                    group_of[(key as u32) as usize] = g as u8;
                }
                start = end;
            }
            cursors[group_count - 1] = start;
            let mut names = vec![generated[0]; slot_count];
            for (slot, &g) in group_of.iter().enumerate() {
                let cursor = &mut cursors[g as usize];
                names[slot] = generated[*cursor];
                *cursor += 1;
            }
            names
        } else {
            let mut keys: Vec<u64> = frequencies
                .iter()
                .enumerate()
                .map(|(slot, &freq)| (u64::from(!freq) << 32) | (slot as u64))
                .collect();
            keys.sort_unstable();
            let mut order: Vec<u32> = keys.into_iter().map(|key| key as u32).collect();
            let mut names = vec![generated[0]; slot_count];
            let mut start = 0;
            while start < generated.len() {
                let len = generated[start].len();
                let mut end = start + 1;
                while end < generated.len() && generated[end].len() == len {
                    end += 1;
                }
                let group = &mut order[start..end];
                group.sort_unstable();
                for (&slot, &name) in group.iter().zip(&generated[start..end]) {
                    names[slot as usize] = name;
                }
                start = end;
            }
            names
        };
        Self {
            slots,
            names,
            exports: Vec::new(),
        }
    }

    /// The slot of a renamed symbol.
    #[inline]
    pub(crate) fn symbol_slot(&self, symbol: SymbolId) -> Option<usize> {
        let slot = *self.slots.get(symbol.index())?;
        (slot != KEPT).then_some(slot as usize)
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Applies the planned renames directly to the AST's binding and reference
    /// nodes.
    pub(crate) fn apply(&self, ast: &mut Ast<'_>, semantic: &Semantic<'_>) {
        if self.names.is_empty() {
            return;
        }
        self.apply_declarations(ast, semantic);
        let (slots, names) = self.slots_and_names(semantic);
        let may_have_ident_name = ast.source_type() == SourceType::Module && !ast.is_ts();
        if !may_have_ident_name {
            for entry in semantic.iter_references() {
                if let Some(symbol) = entry.reference.symbol {
                    // SAFETY: `slots.len() == semantic.symbol_count()` and every
                    // `SymbolId` in `semantic` is in bounds of `semantic`'s symbol table.
                    let slot = unsafe { *slots.get_unchecked(symbol.index()) };
                    if slot != KEPT {
                        let node = entry.reference.node;
                        debug_assert_eq!(ast.node_kind(node), NodeKind::IdentifierReference);
                        debug_assert!((slot as usize) < names.len());
                        // SAFETY: Non-module or TypeScript inputs never rename
                        // `IdentifierName` references; no node kinds change before
                        // this pass and every assigned slot indexes `names`.
                        let ident = unsafe { IdentifierReference::from_node_id_unchecked(node) };
                        let name = unsafe { *names.get_unchecked(slot as usize) };
                        ident.set_name(ast, name);
                    }
                }
            }
        } else {
            apply_module_references(ast, semantic, slots, names);
        }
        self.apply_exports_if_any(ast);
    }

    /// Returns `(slots, names)` after verifying `slots.len() == semantic.symbol_count()`.
    #[inline]
    pub(crate) fn slots_and_names(&self, semantic: &Semantic<'_>) -> (&[u32], &[AstUtf8]) {
        assert_eq!(self.slots.len(), semantic.symbol_count());
        (self.slots.as_slice(), self.names.as_slice())
    }

    #[inline(always)]
    pub(crate) fn apply_declarations(&self, ast: &mut Ast<'_>, semantic: &Semantic<'_>) {
        let (slots, names) = self.slots_and_names(semantic);
        for entry in semantic.iter_declarations() {
            let sym_idx = entry.declaration.symbol.index();
            // SAFETY: `slots.len() == semantic.symbol_count()` and every
            // `SymbolId` in `semantic` is in bounds of `semantic`'s symbol table.
            let slot = unsafe { *slots.get_unchecked(sym_idx) };
            if slot != KEPT {
                let node = entry.declaration.node;
                debug_assert_eq!(ast.node_kind(node), NodeKind::BindingIdentifier);
                debug_assert!((slot as usize) < names.len());
                // SAFETY: `Renames::build` keeps every symbol with a non-
                // `BindingIdentifier` declaration, writes only `KEPT` or
                // `0..names.len()` into `slots`, and no AST node kinds change
                // before `Renames::apply`.
                let binding = unsafe { BindingIdentifier::from_node_id_unchecked(node) };
                let name = unsafe { *names.get_unchecked(slot as usize) };
                binding.set_name(ast, name);
            }
        }
    }

    /// Applies the planned rename (if any) to a single resolved reference.
    ///
    /// `slots` and `names` must come from [`Self::slots_and_names`] for the
    /// same `Semantic` model.
    #[inline(always)]
    pub(crate) fn apply_reference(
        ast: &mut Ast<'_>,
        reference: swc_next_ecma_semantic::Reference,
        symbol: SymbolId,
        slots: &[u32],
        names: &[AstUtf8],
    ) {
        // SAFETY: `slots.len() == semantic.symbol_count()` and every
        // `SymbolId` in `semantic` is in bounds of `semantic`'s symbol table.
        let slot = unsafe { *slots.get_unchecked(symbol.index()) };
        if slot != KEPT {
            let node = reference.node;
            if reference.flags.space == ReferenceSpace::Any
                && ast.node_kind(node) == NodeKind::IdentifierName
            {
                return;
            }
            debug_assert_eq!(ast.node_kind(node), NodeKind::IdentifierReference);
            debug_assert!((slot as usize) < names.len());
            // SAFETY: The only other renamable references are local export
            // names, handled by `apply_exports`. No node kinds change before
            // this pass and every assigned slot indexes `names`.
            let ident = unsafe { IdentifierReference::from_node_id_unchecked(node) };
            let name = unsafe { *names.get_unchecked(slot as usize) };
            ident.set_name(ast, name);
        }
    }

    #[inline]
    pub(crate) fn apply_exports_if_any(&self, ast: &mut Ast<'_>) {
        if !self.exports.is_empty() {
            self.apply_exports(ast);
        }
    }

    #[cold]
    #[inline(never)]
    fn apply_exports(&self, ast: &mut Ast<'_>) {
        for &(specifier, symbol) in &self.exports {
            if let Some(slot) = self.symbol_slot(symbol) {
                // In `export { x }`, both sides can share one AST node.
                // Replace only the local side so the public name survives.
                let name = ast.identifier_name(specifier.local(ast).span(ast), self.names[slot]);
                specifier.set_local(ast, ModuleExportName::IdentifierName(name));
            }
        }
    }
}

#[cold]
#[inline(never)]
fn apply_module_references(
    ast: &mut Ast<'_>,
    semantic: &Semantic<'_>,
    slots: &[u32],
    names: &[AstUtf8],
) {
    for entry in semantic.iter_references() {
        if let Some(symbol) = entry.reference.symbol {
            // SAFETY: `slots.len() == semantic.symbol_count()` and every
            // `SymbolId` in `semantic` is in bounds of `semantic`'s symbol table.
            let slot = unsafe { *slots.get_unchecked(symbol.index()) };
            if slot != KEPT {
                let node = entry.reference.node;
                if entry.reference.flags.space == ReferenceSpace::Any
                    && ast.node_kind(node) == NodeKind::IdentifierName
                {
                    continue;
                }
                debug_assert_eq!(ast.node_kind(node), NodeKind::IdentifierReference);
                debug_assert!((slot as usize) < names.len());
                // SAFETY: The only other renamable references are local
                // export names, handled above. No node kinds change before
                // this pass and every assigned slot indexes `names`.
                let ident = unsafe { IdentifierReference::from_node_id_unchecked(node) };
                let name = unsafe { *names.get_unchecked(slot as usize) };
                ident.set_name(ast, name);
            }
        }
    }
}

/// Collect local specifiers before assigning slots so short names that stay
/// public in shorthand exports can reserve their original spelling.
fn local_exports(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    kept: &mut IdSet<SymbolId>,
) -> Vec<(ExportSpecifier, SymbolId)> {
    let mut exports = Vec::new();
    if ast.source_type() != SourceType::Module || ast.is_ts() {
        return exports;
    }
    for index in ast.root_program().body(ast).iter() {
        let stmt = ast.get_node_in_sub_range(index);
        let Some(export) = stmt.as_export_named_declaration(ast) else {
            continue;
        };
        if export.source(ast).is_some() {
            continue;
        }
        for index in export.specifiers(ast).iter() {
            let specifier = ast.get_node_in_sub_range(index);
            let local = specifier.local(ast);
            let Some(symbol) = semantic
                .reference_of(local.node_id())
                .and_then(|id| semantic.reference(id).symbol)
            else {
                continue;
            };
            let public = match ast.module_export_name_data(specifier.exported(ast)) {
                ModuleExportNameData::IdentifierName(id) => id.name(ast).into(),
                ModuleExportNameData::StringLiteral(lit) => lit.value(ast),
            };
            let name = semantic.symbol_name(symbol);
            if ast.get_wtf8(name) == ast.get_wtf8(public) {
                // A one-byte local adds `a as ` to a shorthand export. Keep
                // the name if even that best case cannot save space overall.
                let other_uses =
                    semantic.declarations(symbol).len() + semantic.uses(symbol).len() - 1;
                if (name.len() as usize - 1) * other_uses <= "a as ".len() {
                    kept.insert(symbol);
                    continue;
                }
            }
            exports.push((specifier, symbol));
        }
    }
    exports
}

/// The scope that the `var` binding of a function declaration would hoist to
/// under Annex B if no lexical declaration of its name prevented it: the
/// function scope of an ordinary sloppy function declared in a block or as the
/// body of an `if` statement.
fn annex_b_target_for(
    semantic: &Semantic<'_>,
    flags: SymbolFlags,
    home: ScopeId,
) -> Option<ScopeId> {
    if !flags.contains(SymbolFlags::FUNCTION)
        || flags.intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION)
    {
        return None;
    }
    let home_scope = semantic.scope(home);
    // The name of an `if` statement body is local to the function's own scope.
    let block_id = if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) {
        home_scope.parent?
    } else if home_scope.kind.is_hoist_target() || home_scope.flags.contains(ScopeFlags::STRICT) {
        return None;
    } else {
        home
    };
    Some(semantic.scope_hoist_target(block_id))
}

enum AnnexBResult {
    None,
    HoistTarget,
    BlockedGlobal,
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn collect_blocked_global_annex_b<I: ScopeIdx>(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    id: SymbolId,
    home: ScopeId,
    home1: I,
    flags: SymbolFlags,
    name_id: AstWtf8,
    scopes: &[ScopeHot<I>],
    deferred_demotions: &mut Vec<SymbolId>,
) {
    let Some(target) = annex_b_target_for(semantic, flags, home) else {
        return;
    };
    if semantic.scope(target).kind == ScopeKind::Global
        && semantic.linked_symbols(id).nth(1).is_none()
    {
        let name = ast.get_wtf8(name_id).as_bytes();
        let mut cur = scopes[home1.to_usize()].parent;
        while cur != I::NONE {
            let current = ScopeId::from_usize(cur.to_usize() - 1);
            if let Some(blocker) = semantic.binding(current, name) {
                deferred_demotions.push(blocker);
            }
            if current == target {
                break;
            }
            cur = scopes[cur.to_usize()].parent;
        }
    }
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn handle_mangled_annex_b<I: ScopeIdx>(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    top_level: bool,
    id: SymbolId,
    home: ScopeId,
    home1: I,
    flags: SymbolFlags,
    name_id: AstWtf8,
    scopes: &[ScopeHot<I>],
    scope_meta: &mut [u32],
    active_scope_count: &mut usize,
    deferred_demotions: &mut Vec<SymbolId>,
) -> AnnexBResult {
    let Some(target) = annex_b_target_for(semantic, flags, home) else {
        return AnnexBResult::None;
    };
    if !top_level
        && semantic.scope(target).kind == ScopeKind::Global
        && semantic.linked_symbols(id).nth(1).is_none()
    {
        let name = ast.get_wtf8(name_id).as_bytes();
        let mut cur = scopes[home1.to_usize()].parent;
        while cur != I::NONE {
            let current = ScopeId::from_usize(cur.to_usize() - 1);
            if let Some(blocker) = semantic.binding(current, name) {
                deferred_demotions.push(blocker);
            }
            if current == target {
                break;
            }
            cur = scopes[cur.to_usize()].parent;
        }
        return AnnexBResult::BlockedGlobal;
    }
    let target_hf = &mut scope_meta[target.index() + 1];
    if (*target_hf & SYM_HEAD_MASK) == NO_SYM {
        *target_hf = (*target_hf & !SYM_HEAD_MASK) | ANNEX_B_EMPTY;
        *active_scope_count += 1;
    }
    AnnexBResult::HoistTarget
}

/// Stack-allocated fast path for tiny single-active-scope JS inputs (`< 16`
/// scopes, `<= 16` symbols, `< 4 KiB` source, no dynamic/TS/JSX/reserved
/// options). Avoids temporary heap allocations and the 2 KiB `renamed_chars`
/// stack array. Returns `None` to fall back to `Renames::build_full`.
#[inline]
fn try_build_tiny(
    ast: &mut Ast<'_>,
    semantic: &Semantic<'_>,
    options: &MangleOptions,
    scope_cap: usize,
    sym_count: usize,
) -> Option<Renames> {
    if sym_count == 0 {
        return Some(Renames::default());
    }
    let program = ast.root_program().node_id();
    let mut scopes = [ScopeHot::<u16> {
        parent: 0,
        subtree_len: 0,
        enclosing_head: 0,
    }; 16];
    let mut scope_meta = [NO_SYM; 16];
    let mut scope_len = 1usize;
    let mut program_scope_0 = None;
    let mut program_scope_1 = None;
    let mut extra_program_scopes = false;
    let mut is_dfs_preorder = true;
    let mut open_scope = 0u16;
    for (id, scope) in semantic.scopes().iter_enumerated() {
        let id1 = (id.index() + 1) as u16;
        if (id1 as usize) != scope_len || scope_len >= 16 {
            return None;
        }
        if scope.node == program {
            if program_scope_0.is_none() {
                program_scope_0 = Some(id);
            } else if program_scope_1.is_none() {
                program_scope_1 = Some(id);
            } else {
                extra_program_scopes = true;
            }
        }
        let parent1 = scope.parent.map_or(0u16, |id| (id.index() + 1) as u16);
        if is_dfs_preorder {
            if id1 == 1 {
                if parent1 != 0 {
                    is_dfs_preorder = false;
                } else {
                    open_scope = 1;
                }
            } else if parent1 != 0 {
                let mut cur = open_scope;
                while cur != parent1 {
                    if cur < parent1 {
                        is_dfs_preorder = false;
                        break;
                    }
                    scopes[cur as usize].subtree_len = id1 - cur;
                    cur = scopes[cur as usize].parent;
                }
                open_scope = id1;
            } else {
                is_dfs_preorder = false;
            }
        } else {
            assert!(parent1 < id1);
        }
        let flags = match scope.kind {
            ScopeKind::Global
            | ScopeKind::Module
            | ScopeKind::Function
            | ScopeKind::StaticBlock
            | ScopeKind::TsModule
            | ScopeKind::FunctionBody => NO_SYM | SCOPE_HOIST_TARGET,
            _ => NO_SYM,
        };
        scopes[scope_len] = ScopeHot {
            parent: parent1,
            subtree_len: 0,
            enclosing_head: 0,
        };
        scope_meta[scope_len] = flags;
        scope_len += 1;
    }
    if is_dfs_preorder && scope_len > 1 {
        let total = scope_len as u16;
        let mut cur = open_scope;
        while cur != 0 {
            scopes[cur as usize].subtree_len = total - cur;
            cur = scopes[cur as usize].parent;
        }
    }
    debug_assert!(scope_len <= scope_cap + 1);

    let top_level = options.top_level;
    let char_freq = options.char_freq;
    let mut one_byte_reserved = 0u128;
    let mut renamed_chars = [0i32; 128];
    let mut slots_buf = [0u32; 16];
    let mut own_symbols = [OwnSymbol {
        tagged_id: 0,
        count: 0,
        prev: NO_SYM,
    }; 16];
    let mut own_len = 0usize;
    let mut active_scope = 0u16;
    const ANNEX_B_FUNC_MASK: u32 = SymbolFlags::FUNCTION.bits()
        | SymbolFlags::FUNCTION_EXPRESSION.bits()
        | SymbolFlags::NON_ANNEX_B_FUNCTION.bits();
    const LINKABLE_FLAGS: SymbolFlags = SymbolFlags::FUNCTION_SCOPED_VAR
        .union(SymbolFlags::CATCH_VAR)
        .union(SymbolFlags::PARAMETER)
        .union(SymbolFlags::FUNCTION);

    for id in semantic.symbol_ids() {
        let sym_idx = id.index();
        let first_decl = semantic.declaration(semantic.symbol_declaration(id));
        let home = first_decl.scope;
        let home1 = (home.index() + 1) as u16;
        let flags = semantic.symbol_flags(id);
        let name_id = semantic.symbol_name(id);
        debug_assert_eq!(ast.node_kind(first_decl.node), NodeKind::BindingIdentifier);

        let is_program = Some(home) == program_scope_0
            || Some(home) == program_scope_1
            || (extra_program_scopes && semantic.scope(home).node == program);
        let is_kept = (is_program && (!top_level || flags.contains(SymbolFlags::EXPORTED)))
            || (name_id.len() == 9
                && matches!(
                    ast.get_wtf8(name_id).as_bytes(),
                    b"arguments" | b"__proto__"
                ))
            || (flags.intersects(LINKABLE_FLAGS) && semantic.linked_symbols(id).nth(1).is_some());
        if is_kept {
            if !top_level
                && (flags.bits() & ANNEX_B_FUNC_MASK) == SymbolFlags::FUNCTION.bits()
                && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                    || (scope_meta[home1 as usize] & SCOPE_HOIST_TARGET) == 0)
            {
                return None;
            }
            if name_id.len() == 1 {
                let b0 = ast.get_wtf8(name_id).as_bytes()[0];
                if b0 < 128 {
                    one_byte_reserved |= 1u128 << b0;
                }
            }
            slots_buf[sym_idx] = KEPT;
            continue;
        }
        if semantic.declarations(id).len() > 1 {
            return None;
        }
        if (flags.bits() & ANNEX_B_FUNC_MASK) == SymbolFlags::FUNCTION.bits()
            && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || (scope_meta[home1 as usize] & SCOPE_HOIST_TARGET) == 0)
        {
            return None;
        }
        if active_scope == 0 {
            active_scope = home1;
        } else if active_scope != home1 {
            return None;
        }
        let count = 1 + semantic.uses(id).len() as u32;
        let h32 = u32::from(home1);
        slots_buf[sym_idx] = h32 | (h32 << 16);
        if char_freq {
            let c = count as i32;
            for &byte in ast.get_wtf8(name_id).as_bytes() {
                renamed_chars[usize::from(byte.min(127))] += c;
            }
        }
        let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
        own_symbols[own_len] = OwnSymbol {
            tagged_id: (sym_idx as u32) | if last { LAST_FLAG } else { 0 },
            count,
            prev: NO_SYM,
        };
        own_len += 1;
    }
    if own_len == 0 {
        return Some(Renames::default());
    }

    for entry in semantic.iter_references() {
        let reference = entry.reference;
        let Some(symbol) = reference.symbol else {
            let name = semantic.reference_names()[entry.id];
            if name.len() == 1 {
                let b0 = ast.get_utf8(name).as_bytes()[0];
                if b0 < 128 {
                    one_byte_reserved |= 1u128 << b0;
                }
            }
            continue;
        };
        let packed = slots_buf[symbol.index()];
        if packed == KEPT {
            continue;
        }
        if reference.flags.space != ReferenceSpace::Value && !can_rename_reference(ast, reference) {
            return None;
        }
        let home1 = (packed >> 16) as u16;
        let ref1 = (reference.scope.index() + 1) as u16;
        if ref1 != home1 && !is_ancestor(home1, ref1, is_dfs_preorder, &scopes[..scope_len]) {
            return None;
        }
    }

    let mut slot_count = 0usize;
    let mut deferred_last: Option<usize> = None;
    for item in &own_symbols[..own_len] {
        let id_idx = (item.tagged_id & ID_MASK) as usize;
        if (item.tagged_id & LAST_FLAG) != 0 {
            debug_assert!(deferred_last.is_none());
            deferred_last = Some(id_idx);
            continue;
        }
        slots_buf[id_idx] = slot_count as u32;
        slot_count += 1;
    }
    if let Some(id_idx) = deferred_last {
        slots_buf[id_idx] = slot_count as u32;
        slot_count += 1;
    }
    if slot_count == 0 {
        return Some(Renames::default());
    }
    if slot_count > 8 || slot_count + (one_byte_reserved.count_ones() as usize) > FIRST.len() {
        return None;
    }

    let mut generated = Vec::with_capacity(slot_count);
    if char_freq {
        let source_bytes = ast.source().as_bytes();
        let mut scores = [0i32; 54];
        if source_bytes.len() < 256 {
            let mut table = [0u8; 128];
            for &byte in source_bytes {
                table[usize::from(byte.min(127))] += 1;
            }
            for (score, &byte) in scores.iter_mut().zip(FIRST) {
                let index = usize::from(byte);
                *score = i32::from(table[index]) - renamed_chars[index];
            }
        } else {
            let mut table = [0u16; 128];
            for &byte in source_bytes {
                table[usize::from(byte.min(127))] += 1;
            }
            for (score, &byte) in scores.iter_mut().zip(FIRST) {
                let index = usize::from(byte);
                *score = i32::from(table[index]) - renamed_chars[index];
            }
        }
        let mut used_mask = 0u64;
        while generated.len() < slot_count {
            let mut best_idx = 0usize;
            let mut best_score = i32::MIN;
            for (i, &score) in scores.iter().enumerate() {
                if (used_mask & (1u64 << i)) == 0 && score > best_score {
                    best_score = score;
                    best_idx = i;
                }
            }
            used_mask |= 1u64 << best_idx;
            let b0 = FIRST[best_idx];
            if (one_byte_reserved & (1u128 << b0)) == 0 {
                let buf = [b0];
                let name = std::str::from_utf8(&buf).expect("generated names are ASCII");
                generated.push(ast.add_utf8(name));
            }
        }
    } else {
        for &b0 in FIRST {
            if (one_byte_reserved & (1u128 << b0)) == 0 {
                let buf = [b0];
                let name = std::str::from_utf8(&buf).expect("generated names are ASCII");
                generated.push(ast.add_utf8(name));
                if generated.len() == slot_count {
                    break;
                }
            }
        }
    }
    Some(Renames {
        slots: slots_buf[..sym_count].to_vec(),
        names: generated,
        exports: Vec::new(),
    })
}

/// Accumulates `count` for each byte of a renamed identifier into
/// `renamed_chars` using a branchless 1..=4-byte tail (routing unused lanes to
/// byte `0`, which is never in `REST`).
#[inline(always)]
fn add_renamed_chars(mut bytes: &[u8], count: i64, renamed_chars: &mut [i64; 256]) {
    while bytes.len() > 4 {
        renamed_chars[usize::from(bytes[0])] += count;
        renamed_chars[usize::from(bytes[1])] += count;
        renamed_chars[usize::from(bytes[2])] += count;
        renamed_chars[usize::from(bytes[3])] += count;
        bytes = &bytes[4..];
    }
    let len = bytes.len();
    if len > 0 {
        let b0 = bytes[0];
        let b1 = bytes[usize::from(len > 1)];
        let b2 = bytes[if len > 2 { 2 } else { 0 }];
        let b3 = bytes[if len > 3 { 3 } else { 0 }];
        renamed_chars[usize::from(b0)] += count;
        renamed_chars[if len > 1 { usize::from(b1) } else { 0 }] += count;
        renamed_chars[if len > 2 { usize::from(b2) } else { 0 }] += count;
        renamed_chars[if len > 3 { usize::from(b3) } else { 0 }] += count;
    }
}

#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn collect_and_assign_u16(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    options: &MangleOptions,
    program: NodeId,
    kept: &IdSet<SymbolId>,
    mut extra_sites: Vec<(ScopeId, SymbolId)>,
    scope_cap: usize,
    is_ts: bool,
    char_freq: bool,
    reserved: &mut Reserved<'_>,
    renamed_chars: &mut [i64; 256],
) -> (Vec<u32>, Vec<u32>) {
    let top_level = options.top_level;
    let has_dynamic = !dynamic.is_empty();
    let program_flag = if top_level {
        SCOPE_PROGRAM_TOP
    } else {
        SCOPE_KEEP_ALL
    };
    let mut scopes: Vec<ScopeHot<u16>> = Vec::with_capacity(scope_cap + 1);
    let mut scope_meta: Vec<u32> = Vec::with_capacity(scope_cap + 1);
    // 1-based sentinel at index 0 (`NONE`): `head == NO_SYM`, flags == 0.
    scopes.push(ScopeHot {
        parent: 0,
        subtree_len: 0,
        enclosing_head: 0,
    });
    scope_meta.push(NO_SYM);
    let mut is_dfs_preorder = true;
    let mut open_scope = 0u16;
    let mut has_fn_body_scope = false;
    for (id, scope) in semantic.scopes().iter_enumerated() {
        let idx = id.index();
        let id1 = (idx + 1) as u16;
        debug_assert_eq!(scopes.len(), id1 as usize);
        let parent1 = scope.parent.map_or(0u16, |id| (id.index() + 1) as u16);
        if is_dfs_preorder {
            if id1 == 1 {
                if parent1 != 0 {
                    is_dfs_preorder = false;
                } else {
                    open_scope = 1;
                }
            } else if parent1 != 0 {
                debug_assert!(parent1 < id1);
                let mut cur = open_scope;
                while cur != parent1 {
                    if cur < parent1 {
                        is_dfs_preorder = false;
                        break;
                    }
                    // SAFETY: `cur` is a previously pushed 1-based scope index
                    // `< id1 == scopes.len()`.
                    let state = unsafe { scopes.get_unchecked_mut(cur as usize) };
                    state.subtree_len = id1 - cur;
                    cur = state.parent;
                }
                open_scope = id1;
            } else {
                is_dfs_preorder = false;
            }
        } else {
            assert!(parent1 < id1);
        }
        let mut flags = match scope.kind {
            ScopeKind::Global
            | ScopeKind::Module
            | ScopeKind::Function
            | ScopeKind::StaticBlock
            | ScopeKind::TsModule => NO_SYM | SCOPE_HOIST_TARGET,
            ScopeKind::FunctionBody => {
                has_fn_body_scope = true;
                NO_SYM | SCOPE_HOIST_TARGET | SCOPE_FUNCTION_BODY
            }
            ScopeKind::Block => NO_SYM | SCOPE_BLOCK,
            _ => NO_SYM,
        };
        if scope.node == program {
            flags |= program_flag;
        }
        if has_dynamic && dynamic.is_visible(id) {
            flags |= SCOPE_KEEP_ALL;
        }
        scopes.push(ScopeHot {
            parent: parent1,
            subtree_len: 0,
            enclosing_head: 0,
        });
        scope_meta.push(flags);
    }
    if is_dfs_preorder && scopes.len() > 1 {
        let total = scopes.len() as u16;
        let mut cur = open_scope;
        while cur != 0 {
            scopes[cur as usize].subtree_len = total - cur;
            cur = scopes[cur as usize].parent;
        }
    }
    let has_kept = !kept.is_empty();

    let sym_count = semantic.symbol_count();
    let mut own_symbols: Vec<OwnSymbol> = Vec::with_capacity(sym_count);
    let own_ptr = own_symbols.as_mut_ptr();
    let mut own_len = 0usize;
    // Stores `(last_scope: u16, home: u16)` in place (both 1-based,
    // `1..=65534`, so never colliding with `KEPT = u32::MAX`) until
    // slot assignment overwrites each entry with the assigned slot.
    let mut slots: Vec<u32> = Vec::with_capacity(sym_count);
    let slots_ptr = slots.as_mut_ptr();
    let has_reserved_opts = !options.reserved.is_empty();
    let mut kept_flags = SymbolFlags::empty();
    if options.keep_fn_names {
        kept_flags |= SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_EXPRESSION;
    }
    if options.keep_class_names {
        kept_flags |= SymbolFlags::CLASS | SymbolFlags::CLASS_EXPRESSION;
    }
    let mut deferred_demotions: Vec<SymbolId> = Vec::new();
    let mut active_scope_count = 0usize;
    let mut has_annex_b_any = false;
    let mut all_mangled_flags = SymbolFlags::empty();
    const ANNEX_B_FUNC_MASK: u32 = SymbolFlags::FUNCTION.bits()
        | SymbolFlags::FUNCTION_EXPRESSION.bits()
        | SymbolFlags::NON_ANNEX_B_FUNCTION.bits();
    #[cfg(debug_assertions)]
    const LINKABLE_FLAGS: SymbolFlags = SymbolFlags::FUNCTION_SCOPED_VAR
        .union(SymbolFlags::CATCH_VAR)
        .union(SymbolFlags::PARAMETER)
        .union(SymbolFlags::FUNCTION);
    let sym_decls = &semantic.symbol_declarations().raw;
    let sym_flags = &semantic.symbol_flags_slice().raw;
    let sym_names = &semantic.symbol_names().raw;
    assert_eq!(sym_decls.len(), sym_count);
    assert_eq!(sym_flags.len(), sym_count);
    assert_eq!(sym_names.len(), sym_count);
    assert_eq!(scope_meta.len(), scope_cap + 1);

    for sym_idx in 0..sym_count {
        // SAFETY: `sym_idx < sym_count` and all three slices have length `sym_count`.
        let id = unsafe { SymbolId::from_usize_unchecked(sym_idx) };
        let first_decl = semantic.declaration(unsafe { *sym_decls.get_unchecked(sym_idx) });
        let home = first_decl.scope;
        let home1 = (home.index() + 1) as u16;
        let flags = unsafe { *sym_flags.get_unchecked(sym_idx) };
        let name_id = unsafe { *sym_names.get_unchecked(sym_idx) };
        // SAFETY: `home1 <= scope_cap < scope_meta.len()` was asserted above.
        let home_hf_val = unsafe { *scope_meta.get_unchecked(home1 as usize) };

        let non_ident_decl = if is_ts {
            ast.node_kind(first_decl.node) != NodeKind::BindingIdentifier
        } else {
            debug_assert_eq!(ast.node_kind(first_decl.node), NodeKind::BindingIdentifier);
            false
        };
        let is_annex_b_candidate = (flags.bits() & ANNEX_B_FUNC_MASK)
            == SymbolFlags::FUNCTION.bits()
            && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || (home_hf_val & SCOPE_HOIST_TARGET) == 0);
        let scope_keeps = (home_hf_val & SCOPE_KEEP_ALL) != 0
            || ((home_hf_val & SCOPE_PROGRAM_TOP) != 0 && flags.contains(SymbolFlags::EXPORTED));
        let mut is_kept = non_ident_decl || scope_keeps || flags.intersects(kept_flags);
        if !is_kept && (has_reserved_opts || name_id.len() == 9) {
            let name = ast.get_wtf8(name_id).as_bytes();
            if matches!(name, b"arguments" | b"__proto__")
                || (has_reserved_opts
                    && options
                        .reserved
                        .iter()
                        .any(|reserved| reserved.as_bytes() == name))
            {
                is_kept = true;
            }
        }
        if !is_kept && has_kept && kept.contains(id) {
            is_kept = true;
        }
        if !is_kept {
            let may_be_linked = flags
                .intersects(SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::CATCH_VAR)
                || (has_fn_body_scope
                    && flags.contains(SymbolFlags::PARAMETER)
                    && semantic.scope_function_body(home).is_some())
                || is_annex_b_candidate;
            let is_linked = may_be_linked && semantic.linked_symbols(id).nth(1).is_some();
            #[cfg(debug_assertions)]
            debug_assert_eq!(
                is_linked,
                flags.intersects(LINKABLE_FLAGS) && semantic.linked_symbols(id).nth(1).is_some()
            );
            is_kept = is_linked;
        }
        if is_kept {
            if !top_level && is_annex_b_candidate {
                collect_blocked_global_annex_b(
                    ast,
                    semantic,
                    id,
                    home,
                    home1,
                    flags,
                    name_id,
                    &scopes,
                    &mut deferred_demotions,
                );
            }
            if name_id.len() <= 3 {
                reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
            }
            // SAFETY: `sym_idx < sym_count <= slots.capacity()`.
            unsafe { slots_ptr.add(sym_idx).write(KEPT) };
            continue;
        }
        let mut decl_count = 1u32;
        if semantic.declaration_ids(id).len() > 1 {
            let mut declarations = semantic.declarations(id);
            declarations.next();
            let mut decl_kept = false;
            for declaration in declarations {
                let decl_scope = declaration.scope;
                let decl1 = (decl_scope.index() + 1) as u16;
                let decl_non_ident = if is_ts {
                    ast.node_kind(declaration.node) != NodeKind::BindingIdentifier
                } else {
                    debug_assert_eq!(ast.node_kind(declaration.node), NodeKind::BindingIdentifier);
                    false
                };
                if dynamic.is_visible(decl_scope) || decl_non_ident {
                    decl_kept = true;
                    break;
                }
                if decl1 != home1 {
                    if !is_ancestor(home1, decl1, is_dfs_preorder, &scopes) {
                        decl_kept = true;
                        break;
                    }
                    extra_sites.push((decl_scope, id));
                }
                decl_count += 1;
            }
            if decl_kept {
                if !top_level && is_annex_b_candidate {
                    collect_blocked_global_annex_b(
                        ast,
                        semantic,
                        id,
                        home,
                        home1,
                        flags,
                        name_id,
                        &scopes,
                        &mut deferred_demotions,
                    );
                }
                if name_id.len() <= 3 {
                    reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                }
                // SAFETY: `sym_idx < sym_count <= slots.capacity()`.
                unsafe { slots_ptr.add(sym_idx).write(KEPT) };
                continue;
            }
        }
        let count = decl_count + semantic.uses(id).len() as u32;
        let has_annex_b = if is_annex_b_candidate {
            match handle_mangled_annex_b(
                ast,
                semantic,
                top_level,
                id,
                home,
                home1,
                flags,
                name_id,
                &scopes,
                &mut scope_meta,
                &mut active_scope_count,
                &mut deferred_demotions,
            ) {
                AnnexBResult::None => false,
                AnnexBResult::HoistTarget => {
                    has_annex_b_any = true;
                    true
                }
                AnnexBResult::BlockedGlobal => {
                    if name_id.len() <= 3 {
                        reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                    }
                    // SAFETY: `sym_idx < sym_count <= slots.capacity()`.
                    unsafe { slots_ptr.add(sym_idx).write(KEPT) };
                    continue;
                }
            }
        } else {
            false
        };
        let h32 = u32::from(home1);
        // SAFETY: `sym_idx < sym_count == slots.capacity()`.
        unsafe { slots_ptr.add(sym_idx).write(h32 | (h32 << 16)) };
        if char_freq {
            add_renamed_chars(
                ast.get_wtf8(name_id).as_bytes(),
                i64::from(count),
                renamed_chars,
            );
        }
        all_mangled_flags |= flags;
        // The name of a function expression is declared first but takes a
        // slot last, so that it does not shift the parameters.
        let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
        debug_assert!(sym_idx <= ID_MASK as usize);
        let tagged_id = (sym_idx as u32)
            | if last { LAST_FLAG } else { 0 }
            | if has_annex_b { ANNEX_B_FLAG } else { 0 };
        let old_head = home_hf_val & SYM_HEAD_MASK;
        active_scope_count += usize::from(old_head == NO_SYM);
        let extra_flags = if flags.contains(SymbolFlags::CATCH_VAR) {
            SCOPE_HAS_CATCH_VAR
        } else {
            0
        };
        let own_idx = own_len as u32;
        // SAFETY: `own_len < sym_count <= own_symbols.capacity()` and
        // `home1 <= scope_cap < scope_meta.len()`.
        unsafe {
            own_ptr.add(own_len).write(OwnSymbol {
                tagged_id,
                count,
                prev: old_head,
            });
            *scope_meta.get_unchecked_mut(home1 as usize) =
                ((home_hf_val & !SYM_HEAD_MASK) | extra_flags) | own_idx;
        }
        own_len += 1;
    }
    // SAFETY: `slots[0..sym_count]` and `own_symbols[0..own_len]` were
    // initialized above.
    unsafe {
        slots.set_len(sym_count);
        own_symbols.set_len(own_len);
    }
    if own_symbols.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut any_demoted = false;
    if !deferred_demotions.is_empty() {
        for blocker in deferred_demotions {
            if slots[blocker.index()] != KEPT {
                any_demoted = true;
                slots[blocker.index()] = KEPT;
                let name = ast.get_wtf8(semantic.symbol_name(blocker)).as_bytes();
                if char_freq {
                    let count = (semantic.declarations(blocker).len()
                        + semantic.uses(blocker).len()) as i64;
                    for &byte in name {
                        renamed_chars[usize::from(byte)] -= count;
                    }
                }
                reserved.insert_short(name);
            }
        }
    }

    let has_mangled_var = all_mangled_flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR);
    let has_catch_var = all_mangled_flags.contains(SymbolFlags::CATCH_VAR);
    let frequencies = if active_scope_count == 1 && extra_sites.is_empty() {
        assign_single_scope_slots_u16(
            ast,
            semantic,
            is_ts,
            is_dfs_preorder,
            &scopes,
            &own_symbols,
            &mut slots,
            reserved,
            char_freq.then_some(renamed_chars),
        )
    } else {
        mark_and_assign_slots_u16(
            ast,
            semantic,
            is_ts,
            is_dfs_preorder,
            active_scope_count,
            any_demoted,
            has_annex_b_any,
            has_mangled_var,
            has_fn_body_scope || has_catch_var,
            &mut scopes,
            &mut scope_meta,
            &own_symbols,
            &mut slots,
            extra_sites,
            reserved,
            char_freq.then_some(renamed_chars),
        )
    };
    (slots, frequencies)
}

/// Fast path when only a single scope owns mangled symbols: no other active
/// scope exists, so no enclosing-scope conflicts, parameter separation, or
/// Annex B target collisions are possible.
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn assign_single_scope_slots_u16(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    is_ts: bool,
    is_dfs_preorder: bool,
    scopes: &[ScopeHot<u16>],
    own_symbols: &[OwnSymbol],
    slots: &mut [u32],
    reserved: &mut Reserved<'_>,
    mut renamed_chars: Option<&mut [i64; 256]>,
) -> Vec<u32> {
    let all_value_refs_are_ident = !is_ts && semantic.jsx_usages().is_empty();
    let demote_raw = |symbol: SymbolId,
                      slots: &mut [u32],
                      reserved: &mut Reserved<'_>,
                      renamed_chars: Option<&mut [i64; 256]>| {
        if slots[symbol.index()] == KEPT {
            return;
        }
        slots[symbol.index()] = KEPT;
        let name = ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes();
        if let Some(renamed_chars) = renamed_chars {
            let count = (semantic.declarations(symbol).len() + semantic.uses(symbol).len()) as i64;
            for &byte in name {
                renamed_chars[usize::from(byte)] -= count;
            }
        }
        reserved.insert_short(name);
    };
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        let Some(symbol) = reference.symbol else {
            let name = semantic.reference_names()[entry.id];
            if name.len() <= 3 {
                reserved.insert_short(ast.get_utf8(name).as_bytes());
            }
            continue;
        };
        let packed = slots[symbol.index()];
        if packed == KEPT {
            continue;
        }
        if all_value_refs_are_ident && reference.flags.space == ReferenceSpace::Value {
            debug_assert_eq!(ast.node_kind(reference.node), NodeKind::IdentifierReference);
        } else if !can_rename_reference(ast, reference) {
            demote_raw(symbol, slots, reserved, renamed_chars.as_deref_mut());
            continue;
        }
        let home1 = (packed >> 16) as u16;
        let ref1 = (reference.scope.index() + 1) as u16;
        if ref1 != home1 && !is_ancestor(home1, ref1, is_dfs_preorder, scopes) {
            demote_raw(symbol, slots, reserved, renamed_chars.as_deref_mut());
        }
    }

    // `own_symbols` is already in ascending `SymbolId` order since all mangled
    // symbols belong to the single active scope. Move any `FUNCTION_EXPRESSION`
    // name to the end while assigning slots `0, 1, ...`.
    let mut frequencies = Vec::with_capacity(own_symbols.len());
    let mut deferred_last: Option<(usize, u32)> = None;
    for item in own_symbols {
        let id_idx = (item.tagged_id & ID_MASK) as usize;
        if slots[id_idx] == KEPT {
            continue;
        }
        if (item.tagged_id & LAST_FLAG) != 0 {
            debug_assert!(deferred_last.is_none());
            deferred_last = Some((id_idx, item.count));
            continue;
        }
        slots[id_idx] = frequencies.len() as u32;
        frequencies.push(item.count);
    }
    if let Some((id_idx, count)) = deferred_last {
        slots[id_idx] = frequencies.len() as u32;
        frequencies.push(count);
    }
    frequencies
}

/// Rewrites `scopes[i].parent` to skip empty scopes in place, builds
/// `nearest_active` (1-based) and `active_scopes` (scopes with own symbols),
/// and finalizes `SCOPE_SEPARATES_PARAMS` in `scope_meta`.
fn shortcut_empty_scopes<I: ScopeIdx>(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    active_scope_count: usize,
    check_separates_params: bool,
    scopes: &mut [ScopeHot<I>],
    scope_meta: &mut [u32],
) -> (Vec<I>, Vec<I>) {
    assert_eq!(scopes.len(), scope_meta.len());
    let scope_count = scopes.len() - 1;
    let mut nearest_active: Vec<I> = Vec::with_capacity(scopes.len());
    nearest_active.push(I::NONE);
    let mut active_scopes: Vec<I> = Vec::with_capacity(active_scope_count + 1);
    let active_ptr = active_scopes.as_mut_ptr();
    let nearest_ptr = nearest_active.as_mut_ptr();
    let mut active_len = 0usize;
    if !check_separates_params {
        for i in 1..=scope_count {
            let idx = I::from_usize(i);
            // SAFETY: `i < scopes.len() == scope_meta.len()`, `old_p < i`
            // (parent scopes are created before children), `nearest_active`
            // has capacity `scopes.len()`, and `active_len <= active_scope_count`.
            unsafe {
                let head = *scope_meta.get_unchecked(i) & SYM_HEAD_MASK;
                let is_active = head != NO_SYM;
                let has_own = head < ANNEX_B_EMPTY;
                let state = scopes.get_unchecked_mut(i);
                let old_p = state.parent.to_usize();
                debug_assert!(old_p < i);
                let active_p = *nearest_ptr.add(old_p);
                nearest_ptr
                    .add(i)
                    .write(if is_active { idx } else { active_p });
                state.parent = active_p;
                debug_assert!(active_len <= active_scope_count);
                active_ptr.add(active_len).write(idx);
                active_len += usize::from(has_own);
            }
        }
    } else {
        for i in 1..=scope_count {
            let idx = I::from_usize(i);
            // SAFETY: same invariants as above; `old_p < i < scope_meta.len()`.
            let (hf, has_own, old_p, p_hf) = unsafe {
                let hf = *scope_meta.get_unchecked(i);
                let head = hf & SYM_HEAD_MASK;
                let is_active = head != NO_SYM;
                let has_own = head < ANNEX_B_EMPTY;
                let state = scopes.get_unchecked_mut(i);
                let old_p = state.parent.to_usize();
                debug_assert!(old_p < i);
                let active_p = *nearest_ptr.add(old_p);
                nearest_ptr
                    .add(i)
                    .write(if is_active { idx } else { active_p });
                state.parent = active_p;
                debug_assert!(active_len <= active_scope_count);
                active_ptr.add(active_len).write(idx);
                active_len += usize::from(has_own);
                let p_hf = *scope_meta.get_unchecked(old_p);
                (hf, has_own, old_p, p_hf)
            };
            // Combine `SCOPE_FUNCTION_BODY` and `(SCOPE_BLOCK && parent CATCH_VAR)`
            // into a single rarely-taken branch (avoiding a 50/50 branch on
            // `SCOPE_BLOCK`).
            if ((hf & SCOPE_FUNCTION_BODY) | (((hf & SCOPE_BLOCK) << 1) & p_hf)) != 0 {
                let separates = has_own
                    && (p_hf & SYM_HEAD_MASK) < ANNEX_B_EMPTY
                    && ((hf & SCOPE_FUNCTION_BODY) != 0
                        || matches!(
                            ast.kind_data(semantic.scope(ScopeId::from_usize(old_p - 1)).node),
                            NodeKindData::CatchClause(catch)
                                if catch.body(ast).node_id()
                                    == semantic.scope(ScopeId::from_usize(i - 1)).node
                        ));
                // SAFETY: `i < scope_meta.len()`.
                unsafe {
                    *scope_meta.get_unchecked_mut(i) = (hf & !SCOPE_FUNCTION_BODY)
                        | if separates { SCOPE_SEPARATES_PARAMS } else { 0 };
                }
            }
        }
    }
    // SAFETY: `nearest_active[0]` was pushed and `1..=scope_count` were written;
    // `active_scopes[0..active_len]` were written above.
    unsafe {
        nearest_active.set_len(scopes.len());
        active_scopes.set_len(active_len);
    }
    (nearest_active, active_scopes)
}

/// Fast path when `< u16::MAX` scopes exist: shortcuts empty scopes in place
/// and packs `(last_scope: u16, home: u16)` inside `slots`.
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn mark_and_assign_slots_u16(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    is_ts: bool,
    is_dfs_preorder: bool,
    active_scope_count: usize,
    mut any_demoted: bool,
    has_annex_b_any: bool,
    has_mangled_var: bool,
    check_separates_params: bool,
    scopes: &mut [ScopeHot<u16>],
    scope_meta: &mut [u32],
    own_symbols: &[OwnSymbol],
    slots: &mut [u32],
    extra_sites: Vec<(ScopeId, SymbolId)>,
    reserved: &mut Reserved<'_>,
    mut renamed_chars: Option<&mut [i64; 256]>,
) -> Vec<u32> {
    let (nearest_active, active_scopes) = shortcut_empty_scopes(
        ast,
        semantic,
        active_scope_count,
        check_separates_params,
        scopes,
        scope_meta,
    );
    // 0-based slice mapping `ScopeId::index() -> nearest active 1-based scope`.
    let raw_to_act = &nearest_active[1..];

    let mut enclosing_pairs: Vec<EnclosingPair<u16>> = if own_symbols.len() >= 64 {
        Vec::with_capacity(own_symbols.len() * 2)
    } else {
        Vec::new()
    };
    for (scope, id) in extra_sites {
        let packed = slots[id.index()];
        if packed == KEPT {
            continue;
        }
        let act = raw_to_act[scope.index()];
        let last = packed as u16;
        let home = (packed >> 16) as u16;
        // A hoisted var alias can be read outside its initializer's scope.
        if act == home || act == last || !is_ancestor(home, act, is_dfs_preorder, scopes) {
            continue;
        }
        let ok = mark_enclosing_path(
            act,
            home,
            last,
            id.index() as u32,
            is_dfs_preorder,
            scopes,
            &mut enclosing_pairs,
        );
        debug_assert!(ok);
        slots[id.index()] = (packed & 0xFFFF_0000) | u32::from(act);
    }

    let all_value_refs_are_ident = !is_ts && semantic.jsx_usages().is_empty();
    if own_symbols.len() >= 64 && all_value_refs_are_ident {
        scan_references_chunked_u16(
            ast,
            semantic,
            is_dfs_preorder,
            raw_to_act,
            scopes,
            slots,
            &mut enclosing_pairs,
            reserved,
            renamed_chars.as_deref_mut(),
            &mut any_demoted,
        );
    } else {
        for entry in semantic.iter_references() {
            let reference = entry.reference;
            let Some(symbol) = reference.symbol else {
                let name = semantic.reference_names()[entry.id];
                if name.len() <= 3 {
                    reserved.insert_short(ast.get_utf8(name).as_bytes());
                }
                continue;
            };
            let packed = slots[symbol.index()];
            if packed == KEPT {
                continue;
            }
            if all_value_refs_are_ident && reference.flags.space == ReferenceSpace::Value {
                debug_assert_eq!(ast.node_kind(reference.node), NodeKind::IdentifierReference);
            } else if !can_rename_reference(ast, reference) {
                any_demoted = true;
                demote_symbol_in_slots(
                    ast,
                    semantic,
                    symbol,
                    slots,
                    reserved,
                    renamed_chars.as_deref_mut(),
                );
                continue;
            }
            let act = raw_to_act[reference.scope.index()];
            let last = packed as u16;
            let home = (packed >> 16) as u16;
            if act == home || act == last {
                continue;
            }
            if mark_enclosing_path(
                act,
                home,
                last,
                symbol.index() as u32,
                is_dfs_preorder,
                scopes,
                &mut enclosing_pairs,
            ) {
                slots[symbol.index()] = (packed & 0xFFFF_0000) | u32::from(act);
            } else {
                any_demoted = true;
                demote_symbol_in_slots(
                    ast,
                    semantic,
                    symbol,
                    slots,
                    reserved,
                    renamed_chars.as_deref_mut(),
                );
            }
        }
    }
    let enclosing_flat = flatten_enclosing_pairs(scopes, enclosing_pairs);
    assign_slots(
        semantic,
        any_demoted,
        has_annex_b_any,
        has_mangled_var,
        &active_scopes,
        scopes,
        scope_meta,
        own_symbols,
        &enclosing_flat,
        slots,
    )
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn collect_and_assign_u32(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    options: &MangleOptions,
    program: NodeId,
    kept: &IdSet<SymbolId>,
    mut extra_sites: Vec<(ScopeId, SymbolId)>,
    scope_cap: usize,
    reserved: &mut Reserved<'_>,
    renamed_chars: &mut [i64; 256],
) -> (Vec<u32>, Vec<u32>) {
    let mut scopes: Vec<ScopeHot<u32>> = Vec::with_capacity(scope_cap + 1);
    let mut scope_meta: Vec<u32> = Vec::with_capacity(scope_cap + 1);
    scopes.push(ScopeHot {
        parent: 0,
        subtree_len: 0,
        enclosing_head: 0,
    });
    scope_meta.push(NO_SYM);
    let mut program_scope_0 = None;
    let mut program_scope_1 = None;
    let mut extra_program_scopes = false;
    let mut is_dfs_preorder = true;
    let mut open_scope = 0u32;
    for (id, scope) in semantic.scopes().iter_enumerated() {
        let idx = id.index();
        let id1 = (idx + 1) as u32;
        debug_assert_eq!(scopes.len(), id1 as usize);
        if scope.node == program {
            if program_scope_0.is_none() {
                program_scope_0 = Some(id);
            } else if program_scope_1.is_none() {
                program_scope_1 = Some(id);
            } else {
                extra_program_scopes = true;
            }
        }
        let parent1 = scope.parent.map_or(0u32, |id| (id.index() + 1) as u32);
        if is_dfs_preorder {
            if id1 == 1 {
                if parent1 != 0 {
                    is_dfs_preorder = false;
                } else {
                    open_scope = 1;
                }
            } else if parent1 != 0 {
                debug_assert!(parent1 < id1);
                let mut cur = open_scope;
                while cur != parent1 {
                    if cur < parent1 {
                        is_dfs_preorder = false;
                        break;
                    }
                    // SAFETY: `cur` is a previously pushed 1-based scope index
                    // `< id1 == scopes.len()`.
                    let state = unsafe { scopes.get_unchecked_mut(cur as usize) };
                    state.subtree_len = id1 - cur;
                    cur = state.parent;
                }
                open_scope = id1;
            } else {
                is_dfs_preorder = false;
            }
        } else {
            assert!(parent1 < id1);
        }
        let flags = match scope.kind {
            ScopeKind::Global
            | ScopeKind::Module
            | ScopeKind::Function
            | ScopeKind::StaticBlock
            | ScopeKind::TsModule => NO_SYM | SCOPE_HOIST_TARGET,
            ScopeKind::FunctionBody => NO_SYM | SCOPE_HOIST_TARGET | SCOPE_FUNCTION_BODY,
            ScopeKind::Block => NO_SYM | SCOPE_BLOCK,
            _ => NO_SYM,
        };
        scopes.push(ScopeHot {
            parent: parent1,
            subtree_len: 0,
            enclosing_head: 0,
        });
        scope_meta.push(flags);
    }
    if is_dfs_preorder && scopes.len() > 1 {
        let total = scopes.len() as u32;
        let mut cur = open_scope;
        while cur != 0 {
            scopes[cur as usize].subtree_len = total - cur;
            cur = scopes[cur as usize].parent;
        }
    }
    let has_kept = !kept.is_empty();
    let sym_count = semantic.symbol_count();
    let mut own_symbols: Vec<OwnSymbol> = Vec::with_capacity(sym_count);
    let mut slots: Vec<u32> = Vec::with_capacity(sym_count);
    let mut sym_marks: Vec<SymMark32> = Vec::with_capacity(sym_count);
    let top_level = options.top_level;
    let has_reserved_opts = !options.reserved.is_empty();
    let char_freq = options.char_freq;
    let is_ts = ast.is_ts();
    let mut kept_flags = SymbolFlags::empty();
    if options.keep_fn_names {
        kept_flags |= SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_EXPRESSION;
    }
    if options.keep_class_names {
        kept_flags |= SymbolFlags::CLASS | SymbolFlags::CLASS_EXPRESSION;
    }
    let has_dynamic = !dynamic.is_empty();
    let mut deferred_demotions: Vec<SymbolId> = Vec::new();
    let mut active_scope_count = 0usize;
    let mut has_annex_b_any = false;
    let mut has_mangled_var = false;
    const ANNEX_B_FUNC_MASK: u32 = SymbolFlags::FUNCTION.bits()
        | SymbolFlags::FUNCTION_EXPRESSION.bits()
        | SymbolFlags::NON_ANNEX_B_FUNCTION.bits();

    for id in semantic.symbol_ids() {
        let sym_idx = id.index();
        let first_decl = semantic.declaration(semantic.symbol_declaration(id));
        let home = first_decl.scope;
        let home1 = (home.index() + 1) as u32;
        let flags = semantic.symbol_flags(id);
        let name_id = semantic.symbol_name(id);
        let is_program = Some(home) == program_scope_0
            || Some(home) == program_scope_1
            || (extra_program_scopes && semantic.scope(home).node == program);
        let non_ident_decl = is_ts && ast.node_kind(first_decl.node) != NodeKind::BindingIdentifier;
        let is_kept = non_ident_decl
            || keeps_name(
                ast,
                semantic,
                dynamic,
                options,
                kept,
                has_kept,
                top_level,
                id,
                home,
                flags,
                kept_flags,
                has_dynamic,
                name_id,
                is_program,
                has_reserved_opts,
            );
        if is_kept {
            if !top_level
                && (flags.bits() & ANNEX_B_FUNC_MASK) == SymbolFlags::FUNCTION.bits()
                && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                    || (scope_meta[home1 as usize] & SCOPE_HOIST_TARGET) == 0)
            {
                collect_blocked_global_annex_b(
                    ast,
                    semantic,
                    id,
                    home,
                    home1,
                    flags,
                    name_id,
                    &scopes,
                    &mut deferred_demotions,
                );
            }
            if name_id.len() <= 3 {
                reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
            }
            slots.push(KEPT);
            sym_marks.push(SymMark32 {
                last_scope: 0,
                home: 0,
            });
            continue;
        }
        let mut decl_count = 1u32;
        let mut declarations = semantic.declarations(id);
        if declarations.len() > 1 {
            declarations.next();
            let mut decl_kept = false;
            for declaration in declarations {
                let decl_scope = declaration.scope;
                let decl1 = (decl_scope.index() + 1) as u32;
                let decl_non_ident =
                    is_ts && ast.node_kind(declaration.node) != NodeKind::BindingIdentifier;
                if dynamic.is_visible(decl_scope) || decl_non_ident {
                    decl_kept = true;
                    break;
                }
                if decl1 != home1 {
                    if !is_ancestor(home1, decl1, is_dfs_preorder, &scopes) {
                        decl_kept = true;
                        break;
                    }
                    extra_sites.push((decl_scope, id));
                }
                decl_count += 1;
            }
            if decl_kept {
                if !top_level
                    && (flags.bits() & ANNEX_B_FUNC_MASK) == SymbolFlags::FUNCTION.bits()
                    && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                        || (scope_meta[home1 as usize] & SCOPE_HOIST_TARGET) == 0)
                {
                    collect_blocked_global_annex_b(
                        ast,
                        semantic,
                        id,
                        home,
                        home1,
                        flags,
                        name_id,
                        &scopes,
                        &mut deferred_demotions,
                    );
                }
                if name_id.len() <= 3 {
                    reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                }
                slots.push(KEPT);
                sym_marks.push(SymMark32 {
                    last_scope: 0,
                    home: 0,
                });
                continue;
            }
        }
        let count = decl_count + semantic.uses(id).len() as u32;
        let home_hf_val = scope_meta[home1 as usize];
        let has_annex_b = if (flags.bits() & ANNEX_B_FUNC_MASK) == SymbolFlags::FUNCTION.bits()
            && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || (home_hf_val & SCOPE_HOIST_TARGET) == 0)
        {
            match handle_mangled_annex_b(
                ast,
                semantic,
                top_level,
                id,
                home,
                home1,
                flags,
                name_id,
                &scopes,
                &mut scope_meta,
                &mut active_scope_count,
                &mut deferred_demotions,
            ) {
                AnnexBResult::None => false,
                AnnexBResult::HoistTarget => {
                    has_annex_b_any = true;
                    true
                }
                AnnexBResult::BlockedGlobal => {
                    if name_id.len() <= 3 {
                        reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                    }
                    slots.push(KEPT);
                    sym_marks.push(SymMark32 {
                        last_scope: 0,
                        home: 0,
                    });
                    continue;
                }
            }
        } else {
            false
        };
        slots.push(0);
        sym_marks.push(SymMark32 {
            last_scope: home1,
            home: home1,
        });
        if char_freq {
            let c = i64::from(count);
            for &byte in ast.get_wtf8(name_id).as_bytes() {
                renamed_chars[usize::from(byte)] += c;
            }
        }
        let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
        has_mangled_var |= flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR);
        let tagged_id = (sym_idx as u32)
            | if last { LAST_FLAG } else { 0 }
            | if has_annex_b { ANNEX_B_FLAG } else { 0 };
        let old_head = home_hf_val & SYM_HEAD_MASK;
        active_scope_count += usize::from(old_head == NO_SYM);
        let extra_flags = if flags.contains(SymbolFlags::CATCH_VAR) {
            SCOPE_HAS_CATCH_VAR
        } else {
            0
        };
        let own_idx = own_symbols.len() as u32;
        own_symbols.push(OwnSymbol {
            tagged_id,
            count,
            prev: old_head,
        });
        scope_meta[home1 as usize] = ((home_hf_val & !SYM_HEAD_MASK) | extra_flags) | own_idx;
    }
    if own_symbols.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut any_demoted = false;
    for blocker in deferred_demotions {
        if slots[blocker.index()] != KEPT {
            any_demoted = true;
            slots[blocker.index()] = KEPT;
            sym_marks[blocker.index()].last_scope = 0;
            let name = ast.get_wtf8(semantic.symbol_name(blocker)).as_bytes();
            if char_freq {
                let count =
                    (semantic.declarations(blocker).len() + semantic.uses(blocker).len()) as i64;
                for &byte in name {
                    renamed_chars[usize::from(byte)] -= count;
                }
            }
            reserved.insert_short(name);
        }
    }

    let (nearest_active, active_scopes) = shortcut_empty_scopes(
        ast,
        semantic,
        active_scope_count,
        true,
        &mut scopes,
        &mut scope_meta,
    );
    let raw_to_act = &nearest_active[1..];
    let mut enclosing_pairs: Vec<EnclosingPair<u32>> = Vec::with_capacity(own_symbols.len() * 2);
    for (scope, id) in extra_sites {
        let mark = &mut sym_marks[id.index()];
        if mark.last_scope == 0 {
            continue;
        }
        let act = raw_to_act[scope.index()];
        if act == mark.home
            || act == mark.last_scope
            || !is_ancestor(mark.home, act, is_dfs_preorder, &scopes)
        {
            continue;
        }
        let ok = mark_enclosing_path(
            act,
            mark.home,
            mark.last_scope,
            id.index() as u32,
            is_dfs_preorder,
            &mut scopes,
            &mut enclosing_pairs,
        );
        debug_assert!(ok);
        mark.last_scope = act;
    }

    let all_value_refs_are_ident = !is_ts && semantic.jsx_usages().is_empty();
    let mut renamed_chars = char_freq.then_some(renamed_chars);
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        let Some(symbol) = reference.symbol else {
            let name = semantic.reference_names()[entry.id];
            if name.len() <= 3 {
                reserved.insert_short(ast.get_utf8(name).as_bytes());
            }
            continue;
        };
        let mark = &mut sym_marks[symbol.index()];
        let last_scope = mark.last_scope;
        if last_scope == 0 {
            continue;
        }
        if all_value_refs_are_ident && reference.flags.space == ReferenceSpace::Value {
            debug_assert_eq!(ast.node_kind(reference.node), NodeKind::IdentifierReference);
        } else if !can_rename_reference(ast, reference) {
            any_demoted = true;
            mark.last_scope = 0;
            demote_symbol_in_slots(
                ast,
                semantic,
                symbol,
                &mut slots,
                reserved,
                renamed_chars.as_deref_mut(),
            );
            continue;
        }
        let act = raw_to_act[reference.scope.index()];
        let home = mark.home;
        if act == home || act == last_scope {
            continue;
        }
        if mark_enclosing_path(
            act,
            home,
            last_scope,
            symbol.index() as u32,
            is_dfs_preorder,
            &mut scopes,
            &mut enclosing_pairs,
        ) {
            mark.last_scope = act;
        } else {
            any_demoted = true;
            mark.last_scope = 0;
            demote_symbol_in_slots(
                ast,
                semantic,
                symbol,
                &mut slots,
                reserved,
                renamed_chars.as_deref_mut(),
            );
        }
    }
    drop(sym_marks);
    let enclosing_flat = flatten_enclosing_pairs(&mut scopes, enclosing_pairs);
    let frequencies = assign_slots(
        semantic,
        any_demoted,
        has_annex_b_any,
        has_mangled_var,
        &active_scopes,
        &scopes,
        &scope_meta,
        &own_symbols,
        &enclosing_flat,
        &mut slots,
    );
    (slots, frequencies)
}

/// Converts per-scope enclosing counts in `scopes[*].enclosing_head` and the
/// flat list of `(symbol_idx, scope)` pairs into a contiguous CSR array so
/// `assign_slots` reads each scope's enclosing symbols sequentially without
/// linked-list pointer chasing.
///
/// After this call, scope `i` (`1 <= i < scopes.len()`) owns the slice
/// `flat[scopes[i - 1].enclosing_head as usize .. scopes[i].enclosing_head as usize]`.
fn flatten_enclosing_pairs<I: ScopeIdx>(
    scopes: &mut [ScopeHot<I>],
    enclosing_pairs: Vec<EnclosingPair<I>>,
) -> Vec<u32> {
    if enclosing_pairs.is_empty() {
        return Vec::new();
    }
    let mut total = 0u32;
    for state in &mut scopes[1..] {
        let count = state.enclosing_head;
        state.enclosing_head = total;
        total += count;
    }
    debug_assert_eq!(total as usize, enclosing_pairs.len());
    let mut flat: Vec<u32> = Vec::with_capacity(total as usize);
    let flat_ptr = flat.as_mut_ptr();
    for pair in &enclosing_pairs {
        let idx = pair.scope.to_usize();
        debug_assert!(idx > 0 && idx < scopes.len());
        // SAFETY: `pair.scope` is a valid 1-based scope index `< scopes.len()`,
        // and each scope's cursor advances strictly within its disjoint prefix
        // slice `[start_i, start_i + count_i)` inside `0..total`.
        unsafe {
            let cursor = &mut scopes.get_unchecked_mut(idx).enclosing_head;
            let pos = *cursor as usize;
            *cursor = (pos + 1) as u32;
            flat_ptr.add(pos).write(pair.symbol_idx);
        }
    }
    // SAFETY: Every element in `0..total` was initialized exactly once above.
    unsafe {
        flat.set_len(total as usize);
    }
    flat
}

#[inline(never)]
fn block_hoisting_declarations_bits(
    semantic: &Semantic<'_>,
    scope_idx: usize,
    slots: &[u32],
    blocked_lo: &mut u64,
    hi_or: &mut u32,
) {
    let scope_id = ScopeId::from_usize(scope_idx - 1);
    for declaration in semantic.hoisting_declarations(scope_id) {
        let slot = slots[semantic.declaration(declaration).symbol.index()];
        if slot != KEPT {
            *blocked_lo |= u64::from(slot < 64) << (slot & 63);
            *hi_or |= slot;
        }
    }
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn populate_blocked_hi<I: ScopeIdx>(
    semantic: &Semantic<'_>,
    scope: usize,
    hf: u32,
    state: ScopeHot<I>,
    enc_start: usize,
    enc_end: usize,
    stamp: u32,
    freq_len: usize,
    has_mangled_var: bool,
    scope_meta: &[u32],
    own_symbols: &[OwnSymbol],
    enclosing_flat: &[u32],
    slots: &[u32],
    blocked: &mut Vec<u32>,
) {
    if blocked.len() < freq_len {
        blocked.resize(freq_len, KEPT);
    }
    for &sym_idx in &enclosing_flat[enc_start..enc_end] {
        let slot = slots[sym_idx as usize];
        if slot != KEPT && slot >= 64 {
            blocked[slot as usize] = stamp;
        }
    }
    if has_mangled_var && (hf & SCOPE_HOIST_TARGET) == 0 {
        let scope_id = ScopeId::from_usize(scope - 1);
        for declaration in semantic.hoisting_declarations(scope_id) {
            let slot = slots[semantic.declaration(declaration).symbol.index()];
            if slot != KEPT && slot >= 64 {
                blocked[slot as usize] = stamp;
            }
        }
    }
    if (hf & SCOPE_SEPARATES_PARAMS) != 0 {
        let parent_head = scope_meta[state.parent.to_usize()] & SYM_HEAD_MASK;
        if parent_head < ANNEX_B_EMPTY {
            let mut next = parent_head;
            while next < ANNEX_B_EMPTY {
                let item = own_symbols[next as usize];
                let slot = slots[(item.tagged_id & ID_MASK) as usize];
                if slot != KEPT && slot >= 64 {
                    blocked[slot as usize] = stamp;
                }
                next = item.prev;
            }
        }
    }
}

#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn assign_slots<I: ScopeIdx>(
    semantic: &Semantic<'_>,
    any_demoted: bool,
    has_annex_b_any: bool,
    has_mangled_var: bool,
    active_scopes: &[I],
    scopes: &[ScopeHot<I>],
    scope_meta: &[u32],
    own_symbols: &[OwnSymbol],
    enclosing_flat: &[u32],
    slots: &mut [u32],
) -> Vec<u32> {
    // Each symbol takes the lowest slot that no symbol of its scope and no
    // enclosed symbol uses. Active scopes are in topological id order, so
    // ancestor symbols have slots already.
    //
    // Slots `< 64` are tracked in a register bitmask (`blocked_lo`). Slots
    // `>= 64` only set a flag bit in `hi_or` and lazily populate `blocked` in
    // the rare event a scope exhausts all 64 low slots.
    let mut blocked: Vec<u32> = Vec::new();
    let mut freq_lo = [0u32; 64];
    let mut all_used_lo = 0u64;
    let mut freq_hi: Vec<u32> = Vec::new();
    let mut own: Vec<(u32, u32)> = Vec::new();
    // The slots that the names visible in an Annex B hoist target use.
    let mut hoisted: Option<(ScopeId, Vec<u32>)> = None;
    assert_eq!(slots.len(), semantic.symbol_count());
    assert_eq!(scopes.len(), scope_meta.len());
    for &scope_idx in active_scopes {
        let scope = scope_idx.to_usize();
        debug_assert!(scope > 0 && scope < scopes.len());
        // SAFETY: `active_scopes` only holds valid 1-based scope indices `< scopes.len()`.
        let hf = unsafe { *scope_meta.get_unchecked(scope) };
        let symbol_head = hf & SYM_HEAD_MASK;
        debug_assert!(symbol_head < ANNEX_B_EMPTY);
        // SAFETY: `scope > 0 && scope < scopes.len()`.
        let enc_start = unsafe { scopes.get_unchecked(scope - 1).enclosing_head } as usize;
        let state = unsafe { *scopes.get_unchecked(scope) };
        let enc_end = state.enclosing_head as usize;
        let stamp = scope as u32;
        let mut blocked_lo = 0u64;
        let mut hi_or = 0u32;
        if enc_start != enc_end {
            debug_assert!(enc_start <= enc_end && enc_end <= enclosing_flat.len());
            // SAFETY: `flatten_enclosing_pairs` guarantees `enc_start..enc_end`
            // is in bounds of `enclosing_flat`, and every stored `sym_idx` is
            // `< slots.len()`.
            let enc_syms = unsafe { enclosing_flat.get_unchecked(enc_start..enc_end) };
            if !any_demoted {
                for &sym_idx in enc_syms {
                    let slot = unsafe { *slots.get_unchecked(sym_idx as usize) };
                    debug_assert_ne!(slot, KEPT);
                    blocked_lo |= u64::from(slot < 64) << (slot & 63);
                    hi_or |= slot;
                }
            } else {
                for &sym_idx in enc_syms {
                    let slot = unsafe { *slots.get_unchecked(sym_idx as usize) };
                    if slot != KEPT {
                        blocked_lo |= u64::from(slot < 64) << (slot & 63);
                        hi_or |= slot;
                    }
                }
            }
        }
        // A `var` declaration in a block also occurs in the blocks it hoists
        // through, where it conflicts with their bindings, as in
        // `{ let a; var a }`. Its home scope is an ancestor hoist target, so
        // its slot is already assigned.
        if has_mangled_var && (hf & SCOPE_HOIST_TARGET) == 0 {
            block_hoisting_declarations_bits(semantic, scope, slots, &mut blocked_lo, &mut hi_or);
        }
        // A lexical declaration of a function body or a `catch` block cannot
        // redeclare a parameter even in a separate scope, and the `var`
        // declarations of a separate function body start with the value of the
        // parameter of the same name.
        if (hf & SCOPE_SEPARATES_PARAMS) != 0 {
            let parent_head = scope_meta[state.parent.to_usize()] & SYM_HEAD_MASK;
            if parent_head < ANNEX_B_EMPTY {
                let mut next = parent_head;
                while next < ANNEX_B_EMPTY {
                    let item = own_symbols[next as usize];
                    let id = (item.tagged_id & ID_MASK) as usize;
                    let slot = slots[id];
                    if slot != KEPT {
                        blocked_lo |= u64::from(slot < 64) << (slot & 63);
                        hi_or |= slot;
                    }
                    next = item.prev;
                }
            }
        }
        // Populate the high slots at most once per scope. Annex B can also
        // reserve a high slot after the initial scan, even when hi_or is low.
        let mut hi_populated = false;
        let mut next_free_hi =
            |mut slot: usize, slots: &[u32], freq_len: usize, blocked: &mut Vec<u32>| {
                if hi_or >= 64 && !hi_populated {
                    populate_blocked_hi(
                        semantic,
                        scope,
                        hf,
                        state,
                        enc_start,
                        enc_end,
                        stamp,
                        freq_len,
                        has_mangled_var,
                        scope_meta,
                        own_symbols,
                        enclosing_flat,
                        slots,
                        blocked,
                    );
                    hi_populated = true;
                }
                if hi_populated || has_annex_b_any {
                    while blocked.get(slot) == Some(&stamp) {
                        slot += 1;
                    }
                }
                slot
            };

        // Symbols take slots in declaration order, so the parameters of
        // different functions get the same names, which compresses better.
        debug_assert!((symbol_head as usize) < own_symbols.len());
        // SAFETY: `symbol_head < ANNEX_B_EMPTY` is an index pushed into `own_symbols`.
        let first_item = unsafe { *own_symbols.get_unchecked(symbol_head as usize) };
        if !has_annex_b_any && !any_demoted && first_item.prev >= ANNEX_B_EMPTY {
            let free_lo = !blocked_lo;
            let chosen = if free_lo != 0 {
                let s = free_lo.trailing_zeros() as usize;
                all_used_lo |= 1u64 << s;
                freq_lo[s] += first_item.count;
                s
            } else {
                let s = next_free_hi(64, slots, 64 + freq_hi.len(), &mut blocked);
                let hi = s - 64;
                if let Some(freq) = freq_hi.get_mut(hi) {
                    *freq += first_item.count;
                } else {
                    if freq_hi.len() < hi {
                        freq_hi.resize(hi, 0);
                    }
                    freq_hi.push(first_item.count);
                }
                s
            };
            // SAFETY: `tagged_id & ID_MASK` is a valid `SymbolId::index() < slots.len()`.
            unsafe {
                *slots.get_unchecked_mut((first_item.tagged_id & ID_MASK) as usize) = chosen as u32;
            }
            continue;
        }
        let small: [(u32, u32); 2];
        let scope_symbols: &[(u32, u32)] = if first_item.prev >= ANNEX_B_EMPTY {
            small = [(first_item.tagged_id, first_item.count), (0, 0)];
            &small[..1]
        } else {
            // SAFETY: `prev < ANNEX_B_EMPTY` is a valid `own_symbols` index.
            let second_item = unsafe { *own_symbols.get_unchecked(first_item.prev as usize) };
            if second_item.prev >= ANNEX_B_EMPTY {
                // Two symbols in reverse declaration order: `(second_item, first_item)`.
                if (second_item.tagged_id & LAST_FLAG) != 0
                    && (first_item.tagged_id & LAST_FLAG) == 0
                {
                    small = [
                        (first_item.tagged_id, first_item.count),
                        (second_item.tagged_id, second_item.count),
                    ];
                } else {
                    small = [
                        (second_item.tagged_id, second_item.count),
                        (first_item.tagged_id, first_item.count),
                    ];
                }
                &small[..2]
            } else {
                own.clear();
                own.push((first_item.tagged_id, first_item.count));
                own.push((second_item.tagged_id, second_item.count));
                let mut has_last =
                    ((first_item.tagged_id | second_item.tagged_id) & LAST_FLAG) != 0;
                let mut next = second_item.prev;
                while next < ANNEX_B_EMPTY {
                    // SAFETY: `next < ANNEX_B_EMPTY` is a valid `own_symbols` index.
                    let item = unsafe { *own_symbols.get_unchecked(next as usize) };
                    has_last |= (item.tagged_id & LAST_FLAG) != 0;
                    own.push((item.tagged_id, item.count));
                    next = item.prev;
                }
                own.reverse();
                if has_last {
                    // Usually only one `FUNCTION_EXPRESSION` name is present;
                    // rotate it to the end in O(N), falling back to sort if
                    // multiple exist.
                    if let Some(first_last) =
                        own.iter().position(|&(tid, _)| (tid & LAST_FLAG) != 0)
                    {
                        if own[first_last + 1..]
                            .iter()
                            .all(|&(tid, _)| (tid & LAST_FLAG) == 0)
                        {
                            own[first_last..].rotate_left(1);
                        } else {
                            // `own` is already in ascending `ID_MASK` order;
                            // stable-partition `LAST_FLAG` entries to the end.
                            let mut last = Vec::new();
                            own.retain(|&item| {
                                if (item.0 & LAST_FLAG) != 0 {
                                    last.push(item);
                                    false
                                } else {
                                    true
                                }
                            });
                            own.extend(last);
                        }
                    }
                }
                &own
            }
        };
        if !has_annex_b_any && !any_demoted {
            let mut free_lo = !blocked_lo;
            let mut hi_slot = 64usize;
            for &(tagged_id, count) in scope_symbols {
                let chosen = if free_lo != 0 {
                    let s = free_lo.trailing_zeros() as usize;
                    free_lo &= free_lo - 1;
                    all_used_lo |= 1u64 << s;
                    freq_lo[s] += count;
                    s
                } else {
                    hi_slot = next_free_hi(hi_slot, slots, 64 + freq_hi.len(), &mut blocked);
                    let s = hi_slot;
                    hi_slot += 1;
                    let hi = s - 64;
                    if let Some(freq) = freq_hi.get_mut(hi) {
                        *freq += count;
                    } else {
                        if freq_hi.len() < hi {
                            freq_hi.resize(hi, 0);
                        }
                        freq_hi.push(count);
                    }
                    s
                };
                // SAFETY: `tagged_id & ID_MASK` is a valid `SymbolId::index() < slots.len()`.
                unsafe {
                    *slots.get_unchecked_mut((tagged_id & ID_MASK) as usize) = chosen as u32;
                }
            }
            continue;
        }
        let mut slot = 0usize;
        for &(tagged_id, count) in scope_symbols {
            let id_idx = (tagged_id & ID_MASK) as usize;
            if any_demoted && slots[id_idx] == KEPT {
                continue;
            }
            if slot < 64 {
                let avail = (!blocked_lo) >> slot;
                if avail != 0 {
                    slot += avail.trailing_zeros() as usize;
                } else {
                    slot = 64;
                }
            }
            if slot >= 64 {
                slot = next_free_hi(slot, slots, 64 + freq_hi.len(), &mut blocked);
            }
            let mut chosen = slot;
            // A sloppy block function that a lexical name keeps from Annex B
            // hoisting can lose that name. Its new name must then be unused
            // where it would hoist to, or the hoisted `var` would overwrite or
            // shadow a binding there.
            if (tagged_id & ANNEX_B_FLAG) != 0 {
                let id = SymbolId::from_usize(id_idx);
                if let Some(target) = annex_b_target_for(
                    semantic,
                    semantic.symbol_flags(id),
                    ScopeId::from_usize(scope - 1),
                ) {
                    let avoided = match &mut hoisted {
                        Some((scope, avoided)) if *scope == target => avoided,
                        hoisted => {
                            let target_idx = target.index() + 1;
                            let mut avoided = Vec::new();
                            let mut next = scope_meta[target_idx] & SYM_HEAD_MASK;
                            while next < ANNEX_B_EMPTY {
                                let item = own_symbols[next as usize];
                                let s = slots[(item.tagged_id & ID_MASK) as usize];
                                if s != KEPT {
                                    avoided.push(s);
                                }
                                next = item.prev;
                            }
                            let t_start = scopes[target_idx - 1].enclosing_head as usize;
                            let t_end = scopes[target_idx].enclosing_head as usize;
                            for &sym_idx in &enclosing_flat[t_start..t_end] {
                                let s = slots[sym_idx as usize];
                                if s != KEPT {
                                    avoided.push(s);
                                }
                            }
                            avoided.sort_unstable();
                            &mut hoisted.insert((target, avoided)).1
                        }
                    };
                    loop {
                        if chosen >= 64 {
                            chosen = next_free_hi(chosen, slots, 64 + freq_hi.len(), &mut blocked);
                        } else if (blocked_lo & (1u64 << chosen)) != 0 {
                            chosen += 1;
                            continue;
                        }
                        if avoided.binary_search(&(chosen as u32)).is_err() {
                            break;
                        }
                        chosen += 1;
                    }
                }
            }
            if chosen < 64 {
                all_used_lo |= 1u64 << chosen;
                freq_lo[chosen] += count;
            } else {
                let hi = chosen - 64;
                if freq_hi.len() <= hi {
                    freq_hi.resize(hi + 1, 0);
                }
                freq_hi[hi] += count;
            }
            slots[id_idx] = chosen as u32;
            if chosen == slot {
                slot += 1;
            } else if chosen < 64 {
                blocked_lo |= 1u64 << chosen;
            } else {
                if blocked.len() <= chosen {
                    blocked.resize(chosen + 1, KEPT);
                }
                blocked[chosen] = stamp;
            }
        }
    }

    if !freq_hi.is_empty() {
        let mut frequencies = Vec::with_capacity(64 + freq_hi.len());
        frequencies.extend_from_slice(&freq_lo);
        frequencies.extend_from_slice(&freq_hi);
        frequencies
    } else if all_used_lo != 0 {
        let slot_count = 64 - all_used_lo.leading_zeros() as usize;
        freq_lo[..slot_count].to_vec()
    } else {
        Vec::new()
    }
}

/// Chunked, branchless-filtered reference scanner for the `u16` in-place
/// `slots` path (all value references are guaranteed `IdentifierReference`).
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn scan_references_chunked_u16(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    is_dfs_preorder: bool,
    raw_to_act: &[u16],
    scopes: &mut [ScopeHot<u16>],
    slots: &mut [u32],
    enclosing_pairs: &mut Vec<EnclosingPair<u16>>,
    reserved: &mut Reserved<'_>,
    mut renamed_chars: Option<&mut [i64; 256]>,
    any_demoted: &mut bool,
) {
    assert_eq!(slots.len(), semantic.symbol_count());
    assert_eq!(raw_to_act.len() + 1, scopes.len());
    assert_eq!(raw_to_act.len(), semantic.scope_count());
    const CHUNK: usize = 32;
    let mut buf = [(0u32, 0u16); CHUNK];
    let mut buf_len = 0usize;

    let flush = |slice: &[(u32, u16)],
                 scopes: &mut [ScopeHot<u16>],
                 enclosing_pairs: &mut Vec<EnclosingPair<u16>>,
                 slots: &mut [u32],
                 reserved: &mut Reserved<'_>,
                 renamed_chars: &mut Option<&mut [i64; 256]>,
                 any_demoted: &mut bool| {
        if is_dfs_preorder {
            for &(sym_idx, act) in slice {
                // SAFETY: `sym_idx` is a valid `SymbolId::index() < slots.len()`.
                let packed = unsafe { *slots.get_unchecked(sym_idx as usize) };
                if packed == KEPT {
                    continue;
                }
                let last = packed as u16;
                if act == last {
                    continue;
                }
                let home = (packed >> 16) as u16;
                if mark_enclosing_path_dfs_u16(act, home, last, sym_idx, scopes, enclosing_pairs) {
                    // SAFETY: `sym_idx < slots.len()`.
                    unsafe {
                        *slots.get_unchecked_mut(sym_idx as usize) =
                            (packed & 0xFFFF_0000) | u32::from(act);
                    }
                } else {
                    *any_demoted = true;
                    demote_symbol_in_slots(
                        ast,
                        semantic,
                        SymbolId::from_usize(sym_idx as usize),
                        slots,
                        reserved,
                        renamed_chars.as_deref_mut(),
                    );
                }
            }
        } else {
            for &(sym_idx, act) in slice {
                // SAFETY: `sym_idx` is a valid `SymbolId::index() < slots.len()`.
                let packed = unsafe { *slots.get_unchecked(sym_idx as usize) };
                if packed == KEPT {
                    continue;
                }
                let last = packed as u16;
                if act == last {
                    continue;
                }
                let home = (packed >> 16) as u16;
                if mark_enclosing_path(act, home, last, sym_idx, false, scopes, enclosing_pairs) {
                    // SAFETY: `sym_idx < slots.len()`.
                    unsafe {
                        *slots.get_unchecked_mut(sym_idx as usize) =
                            (packed & 0xFFFF_0000) | u32::from(act);
                    }
                } else {
                    *any_demoted = true;
                    demote_symbol_in_slots(
                        ast,
                        semantic,
                        SymbolId::from_usize(sym_idx as usize),
                        slots,
                        reserved,
                        renamed_chars.as_deref_mut(),
                    );
                }
            }
        }
    };

    for entry in semantic.iter_references() {
        let reference = entry.reference;
        let Some(symbol) = reference.symbol else {
            let name = semantic.reference_names()[entry.id];
            if name.len() <= 3 {
                insert_short_utf8_cold(ast, name, reserved);
            }
            continue;
        };
        if reference.flags.space != ReferenceSpace::Value && !can_rename_reference(ast, reference) {
            if buf_len > 0 {
                flush(
                    &buf[..buf_len],
                    scopes,
                    enclosing_pairs,
                    slots,
                    reserved,
                    &mut renamed_chars,
                    any_demoted,
                );
                buf_len = 0;
            }
            if slots[symbol.index()] != KEPT {
                *any_demoted = true;
                demote_symbol_in_slots(
                    ast,
                    semantic,
                    symbol,
                    slots,
                    reserved,
                    renamed_chars.as_deref_mut(),
                );
            }
            continue;
        }
        debug_assert!(can_rename_reference(ast, reference));
        let sym_idx = symbol.index();
        // SAFETY: `slots.len() == semantic.symbol_count()` and
        // `raw_to_act.len() == total scope slots` were asserted above.
        let packed = unsafe { *slots.get_unchecked(sym_idx) };
        let act = unsafe { *raw_to_act.get_unchecked(reference.scope.index()) };
        let last = packed as u16;
        let home = (packed >> 16) as u16;
        let keep = (packed != KEPT) & (act != home) & (act != last);
        buf[buf_len & (CHUNK - 1)] = (sym_idx as u32, act);
        buf_len += keep as usize;
        if buf_len == CHUNK {
            flush(
                &buf,
                scopes,
                enclosing_pairs,
                slots,
                reserved,
                &mut renamed_chars,
                any_demoted,
            );
            buf_len = 0;
        }
    }
    if buf_len > 0 {
        flush(
            &buf[..buf_len],
            scopes,
            enclosing_pairs,
            slots,
            reserved,
            &mut renamed_chars,
            any_demoted,
        );
    }
}

/// Unchecked DFS-preorder specialization of `mark_enclosing_path` for `u16`
/// scope indices (`scope` and all `scopes[i].parent` must be `< scopes.len()`).
#[inline]
fn mark_enclosing_path_dfs_u16(
    scope: u16,
    home: u16,
    last_scope: u16,
    symbol_idx: u32,
    scopes: &mut [ScopeHot<u16>],
    enclosing_pairs: &mut Vec<EnclosingPair<u16>>,
) -> bool {
    let mut cur = scope;
    if cur > home {
        debug_assert!((cur as usize) < scopes.len());
        // SAFETY: `cur` comes from `raw_to_act` (1..scopes.len()) and each
        // `parent` is strictly smaller (`< scopes.len()`).
        let state = unsafe { scopes.get_unchecked_mut(cur as usize) };
        if last_scope.wrapping_sub(cur) < state.subtree_len {
            return true;
        }
        state.enclosing_head += 1;
        enclosing_pairs.push(EnclosingPair {
            symbol_idx,
            scope: cur,
        });
        cur = state.parent;
        if cur == home {
            return true;
        }
        while cur > home {
            debug_assert!((cur as usize) < scopes.len());
            // SAFETY: `cur` is a `parent` link in `0..scopes.len()`.
            let state = unsafe { scopes.get_unchecked_mut(cur as usize) };
            if last_scope.wrapping_sub(cur) < state.subtree_len {
                return true;
            }
            state.enclosing_head += 1;
            enclosing_pairs.push(EnclosingPair {
                symbol_idx,
                scope: cur,
            });
            cur = state.parent;
        }
    }
    cur == home
}

#[inline]
fn is_ancestor<I: ScopeIdx>(
    home: I,
    scope: I,
    is_dfs_preorder: bool,
    scopes: &[ScopeHot<I>],
) -> bool {
    if is_dfs_preorder {
        scope.wrapping_sub(home) < scopes[home.to_usize()].subtree_len
    } else {
        let mut cur = scope;
        while cur > home {
            let parent = scopes[cur.to_usize()].parent;
            if parent == I::NONE {
                return false;
            }
            debug_assert!(parent < cur);
            cur = parent;
        }
        cur == home
    }
}

/// Marks the active ancestor scopes from `scope` up to `home` (excluding
/// `home`), stopping as soon as an ancestor of `last_scope` is reached when the
/// scope tree is in DFS pre-order. Returns `false` if `home` is not an ancestor
/// of `scope`.
#[inline]
fn mark_enclosing_path<I: ScopeIdx>(
    scope: I,
    home: I,
    last_scope: I,
    symbol_idx: u32,
    is_dfs_preorder: bool,
    scopes: &mut [ScopeHot<I>],
    enclosing_pairs: &mut Vec<EnclosingPair<I>>,
) -> bool {
    let mut cur = scope;
    if is_dfs_preorder {
        if cur > home {
            // Peel the first iteration so common 1-step walks finish without
            // entering the loop.
            let state = &mut scopes[cur.to_usize()];
            if last_scope.wrapping_sub(cur) < state.subtree_len {
                return true;
            }
            state.enclosing_head += 1;
            enclosing_pairs.push(EnclosingPair {
                symbol_idx,
                scope: cur,
            });
            cur = state.parent;
            if cur == home {
                return true;
            }
            while cur > home {
                let state = &mut scopes[cur.to_usize()];
                if last_scope.wrapping_sub(cur) < state.subtree_len {
                    return true;
                }
                state.enclosing_head += 1;
                enclosing_pairs.push(EnclosingPair {
                    symbol_idx,
                    scope: cur,
                });
                cur = state.parent;
            }
        }
    } else {
        while cur > home {
            let state = &mut scopes[cur.to_usize()];
            state.enclosing_head += 1;
            enclosing_pairs.push(EnclosingPair {
                symbol_idx,
                scope: cur,
            });
            cur = state.parent;
        }
    }
    cur == home
}

#[cold]
#[inline(never)]
fn insert_short_utf8_cold(ast: &Ast<'_>, name: AstUtf8, reserved: &mut Reserved<'_>) {
    reserved.insert_short(ast.get_utf8(name).as_bytes());
}

/// A local export is an `IdentifierName` in the alias space. Other
/// `IdentifierName` references, such as type predicates, must keep their names.
#[inline]
fn can_rename_reference(ast: &Ast<'_>, reference: Reference) -> bool {
    match ast.node_kind(reference.node) {
        NodeKind::IdentifierReference => true,
        NodeKind::IdentifierName => {
            reference.flags.space == ReferenceSpace::Any
                && ast.source_type() == SourceType::Module
                && !ast.is_ts()
        }
        _ => false,
    }
}

#[cold]
#[inline(never)]
fn demote_symbol_in_slots(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    symbol: SymbolId,
    slots: &mut [u32],
    reserved: &mut Reserved<'_>,
    renamed_chars: Option<&mut [i64; 256]>,
) {
    slots[symbol.index()] = KEPT;
    let name = ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes();
    if let Some(renamed_chars) = renamed_chars {
        let count = (semantic.declarations(symbol).len() + semantic.uses(symbol).len()) as i64;
        for &byte in name {
            renamed_chars[usize::from(byte)] -= count;
        }
    }
    reserved.insert_short(name);
}

/// Whether a symbol must keep its name for a reason other than its
/// occurrences.
#[expect(clippy::too_many_arguments)]
#[inline(always)]
fn keeps_name(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    options: &MangleOptions,
    kept: &IdSet<SymbolId>,
    has_kept: bool,
    top_level: bool,
    id: SymbolId,
    home: ScopeId,
    flags: SymbolFlags,
    kept_flags: SymbolFlags,
    has_dynamic: bool,
    name_id: AstWtf8,
    is_program: bool,
    has_reserved_opts: bool,
) -> bool {
    // Top-level names are visible to other scripts and modules.
    if (is_program && (!top_level || flags.contains(SymbolFlags::EXPORTED)))
        // The `name` property of a function or class reads its name.
        || flags.intersects(kept_flags)
        // `eval` and `with` look names up at run time.
        || (has_dynamic && dynamic.is_visible(home))
    {
        return true;
    }
    // `var arguments` keeps the arguments object, and the shorthand `{ __proto__ }`
    // defines an own property where `{ __proto__: a }` sets the prototype.
    // Both names are 9 bytes long, so avoid reading the AST string table otherwise.
    if has_reserved_opts || name_id.len() == 9 {
        let name = ast.get_wtf8(name_id).as_bytes();
        if matches!(name, b"arguments" | b"__proto__")
            || (has_reserved_opts
                && options
                    .reserved
                    .iter()
                    .any(|reserved| reserved.as_bytes() == name))
        {
            return true;
        }
    }
    const LINKABLE_FLAGS: SymbolFlags = SymbolFlags::FUNCTION_SCOPED_VAR
        .union(SymbolFlags::CATCH_VAR)
        .union(SymbolFlags::PARAMETER)
        .union(SymbolFlags::FUNCTION);
    (has_kept && kept.contains(id))
        // Linked symbols share one name across scopes.
        || (flags.intersects(LINKABLE_FLAGS) && semantic.linked_symbols(id).nth(1).is_some())
}

/// The symbols whose bindings give their names to anonymous functions or
/// classes, as in `const a = () => {}`, when `keep_fn_names` or
/// `keep_class_names` keeps the `name` property of these values.
fn named_bindings(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    options: &MangleOptions,
) -> IdSet<SymbolId> {
    let mut named = IdSet::default();
    if !options.keep_fn_names && !options.keep_class_names {
        return named;
    }
    for index in 0..ast.node_count() {
        let (target, value) = match ast.kind_data(NodeId::from_usize(index)) {
            NodeKindData::VariableDeclarator(declarator) => {
                let Some(init) = declarator.init(ast) else {
                    continue;
                };
                (declarator.id(ast).node_id(), init)
            }
            NodeKindData::FormalParameter(parameter) => {
                let Some(initializer) = parameter.initializer(ast) else {
                    continue;
                };
                (parameter.pattern(ast).node_id(), initializer)
            }
            NodeKindData::AssignmentPattern(pattern) => {
                (pattern.left(ast).node_id(), pattern.right(ast))
            }
            NodeKindData::AssignmentExpression(assignment)
                if matches!(
                    assignment.operator(ast),
                    AssignmentOperator::Assign
                        | AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::NullishAssign
                ) =>
            {
                (assignment.left(ast).node_id(), assignment.right(ast))
            }
            _ => continue,
        };
        if !takes_name(ast, value, options.keep_fn_names, options.keep_class_names) {
            continue;
        }
        let symbol = match ast.node_kind(target) {
            NodeKind::BindingIdentifier => semantic.symbol_of(target),
            NodeKind::IdentifierReference => semantic
                .reference_of(target)
                .and_then(|reference| semantic.reference(reference).symbol),
            _ => None,
        };
        if let Some(symbol) = symbol {
            named.insert(symbol);
        }
    }
    named
}

/// Whether `value` takes its name from the binding that it is assigned to:
/// an anonymous function or arrow when `functions` is set, or an anonymous
/// class when `classes` is set.
pub(crate) fn takes_name(ast: &Ast<'_>, value: Expr, functions: bool, classes: bool) -> bool {
    match ast.expr_data(skip_parentheses(ast, value)) {
        ExprData::ArrowFunctionExpression(_) => functions,
        ExprData::Function(function) => {
            functions
                && function.function_type(ast) == FunctionType::FunctionExpression
                && function.id(ast).is_none()
        }
        ExprData::Class(class) => {
            classes
                && class.class_type(ast) == ClassType::ClassExpression
                && class.id(ast).is_none()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{
        Ast, BindingIdentifier, DUMMY_SP, NodeId, NodeKindData, SetSpan, Severity, SourceType,
    };
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
    use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};

    use super::Alphabet;
    use crate::{MangleOptions, Minifier, MinifierOptions};

    /// Minifies `source` without compression after the binding named
    /// `spanless` loses its source span, as in an AST from a transform.
    fn mangle_spanless(source: &str, spanless: &str) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The handles below come from this AST.
        let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
        let binding = (0..tree.node_count())
            .map(NodeId::from_usize)
            .find_map(|node| match tree.kind_data(node) {
                NodeKindData::BindingIdentifier(binding)
                    if tree.get_utf8(binding.name(tree)) == spanless =>
                {
                    Some(binding)
                }
                _ => None,
            })
            .unwrap();
        BindingIdentifier::set_span(binding, tree, DUMMY_SP);
        let options = MinifierOptions {
            compress: None,
            ..MinifierOptions::default()
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    /// Whether `source` parses and passes the semantic syntax checks.
    fn is_valid(source: &str) -> bool {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let analysis = analyze(
            &result.ast,
            AnalyzeOptions {
                check_syntax: SyntaxChecks::all(),
            },
        );
        result
            .diagnostics
            .iter()
            .chain(&analysis.diagnostics)
            .all(|diagnostic| diagnostic.severity != Severity::Error)
    }

    #[test]
    fn spanless_declarations() {
        let output = mangle_spanless(
            "function f() { { let block = 1; var hoisted = 2; use(block); } return hoisted; }",
            "hoisted",
        );
        assert!(is_valid(&output));
    }

    #[test]
    fn global_annex_b_blocking() {
        let allocator = Allocator::new();
        let parsed = Parser::init(
            &allocator,
            "{ let blocked = 1; { function blocked() {} } }",
            Options {
                source_type: SourceType::Script,
                ..Options::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        let mut ast = parsed.ast;
        Minifier::minify(
            &mut ast,
            MinifierOptions {
                compress: None,
                ..MinifierOptions::default()
            },
        );
        let output = generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code;
        assert_eq!(output, "{let blocked=1;{function blocked(){}}}");
    }

    #[test]
    fn names() {
        let alphabet = Alphabet::new(&[0; 256]);
        assert_eq!(alphabet.name(0), "a");
        assert_eq!(alphabet.name(53), "_");
        assert_eq!(alphabet.name(54), "aa");
        assert_eq!(alphabet.name(55), "ba");
        assert_eq!(alphabet.name(54 + 54), "ab");
        assert_eq!(alphabet.name(54 + 54 * 64 - 1), "_9");
        assert_eq!(alphabet.name(54 + 54 * 64), "aaa");
    }

    #[test]
    fn frequencies() {
        let mut frequencies = [0; 256];
        frequencies[usize::from(b'e')] = 3;
        frequencies[usize::from(b'1')] = 2;
        frequencies[usize::from(b't')] = 1;
        let alphabet = Alphabet::new(&frequencies);
        assert_eq!(alphabet.name(0), "e");
        assert_eq!(alphabet.name(1), "t");
        assert_eq!(alphabet.name(2), "a");
        assert_eq!(alphabet.name(54), "ee");
        assert_eq!(alphabet.name(54 + 54), "e1");
    }

    #[test]
    fn alphabet_sampling_exact() {
        use super::{REST, SAMPLE_BLOCK, SAMPLE_BLOCKS};

        fn reference_alphabet(source: &[u8], renamed_chars: &[i64; 256]) -> Alphabet {
            let mut table = [0u32; 256];
            let stride = if source.len() < SAMPLE_BLOCK {
                for &byte in source {
                    table[usize::from(byte)] += 1;
                }
                1i64
            } else {
                let blocks = source.len().div_ceil(SAMPLE_BLOCK);
                let stride = blocks.div_ceil(SAMPLE_BLOCKS).max(1);
                for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                    for &byte in block {
                        table[usize::from(byte)] += 1;
                    }
                }
                stride as i64
            };
            let scores = std::array::from_fn(|index| {
                let b = usize::from(REST[index]);
                i64::from(table[b]) * stride - renamed_chars[b]
            });
            Alphabet::from_rest_scores(&scores)
        }

        let mut renamed = [0i64; 256];
        renamed[usize::from(b'e')] = 17;
        renamed[usize::from(b'a')] = 5;

        for len in [
            0,
            37,
            SAMPLE_BLOCK - 1,
            SAMPLE_BLOCK,
            SAMPLE_BLOCK * 3 + 7,
            260 * 1024 + 13,
            SAMPLE_BLOCK * (SAMPLE_BLOCKS + 10) + 5,
        ] {
            let source: Vec<u8> = (0..len)
                .map(|i| b' ' + ((i * 31 + (i >> 4)) % 95) as u8)
                .collect();
            let actual = Alphabet::from_bytes(&source, &renamed);
            let expected = reference_alphabet(&source, &renamed);
            assert_eq!(actual.first, expected.first, "first mismatch for len={len}");
            assert_eq!(actual.rest, expected.rest, "rest mismatch for len={len}");
        }
    }

    #[test]
    fn mangle_edge_cases() {
        use swc_next_ecma_ast::Lang;

        let minify_with = |source: &str, lang: Lang| -> String {
            let allocator = Allocator::new();
            let result = Parser::init(
                &allocator,
                source,
                Options {
                    lang,
                    ..Options::default()
                },
                NoTokenParserConfig,
            )
            .parse();
            assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
            let mut ast = result.ast;
            Minifier::minify(
                &mut ast,
                MinifierOptions {
                    compress: None,
                    ..MinifierOptions::default()
                },
            );
            generate(
                &ast,
                GeneratorOptions {
                    minify: true,
                    ..GeneratorOptions::default()
                },
            )
            .code
        };

        // Decorated class declaration whose decorator creates a nested scope
        // produces a non-DFS scope ordering.
        let out = minify_with(
            "function f() { let outer = 1; @((target) => { let inner = outer; return target; }) class C { m() { let local = outer; return local; } } return C; }",
            Lang::Js,
        );
        assert!(out.contains("class "), "{out}");

        // Sloppy Annex B block function whose hoist target has no own symbols
        // must still avoid outer symbols referenced inside the hoist target.
        let out = minify_with(
            "function outer(first) { function empty() { { function blk() {} use(first, blk); } } return empty; }",
            Lang::Js,
        );
        assert!(is_valid(&out), "{out}");

        // Demoting all renamable symbols (via JSX references) must not panic
        // and must preserve the demoted name.
        let out = minify_with(
            "function f() { const Comp = () => null; return <Comp />; }",
            Lang::Jsx,
        );
        assert!(out.contains("Comp"), "{out}");
    }

    #[test]
    fn char_freq_option() {
        let minify_script = |source: &str, compress: bool, mangle: MangleOptions| -> String {
            let allocator = Allocator::new();
            let parsed = Parser::init(
                &allocator,
                source,
                Options {
                    source_type: SourceType::Script,
                    ..Options::default()
                },
                NoTokenParserConfig,
            )
            .parse();
            assert!(parsed.diagnostics.is_empty());
            let mut ast = parsed.ast;
            Minifier::minify(
                &mut ast,
                MinifierOptions {
                    define: None,
                    compress: compress.then(Default::default),
                    mangle: Some(mangle),
                },
            );
            generate(
                &ast,
                GeneratorOptions {
                    minify: true,
                    ..GeneratorOptions::default()
                },
            )
            .code
        };

        let default_mangle = MangleOptions::default();
        let fixed_mangle = MangleOptions {
            char_freq: false,
            ..MangleOptions::default()
        };
        let fixed_reserved = MangleOptions {
            char_freq: false,
            reserved: vec!["a".into()],
            ..MangleOptions::default()
        };

        let card = r#"function card(ctx){var r=ctx.i(1);function Card({title,count}){const[open,setOpen]=(0,r.useState)(false);return(0,r.jsx)("div",{onClick:()=>setOpen(!open),children:[title,count]})}ctx.s(["Card",Card])}"#;
        let list = r#"function list(ctx){var r=ctx.i(1);function List({items,label}){const[selected,setSelected]=(0,r.useState)(null);return(0,r.jsx)("ul",{"aria-label":label,children:items.map(item=>(0,r.jsx)("li",{onClick:()=>setSelected(item),children:item}))})}ctx.s(["List",List])}"#;

        let out = minify_script(card, true, fixed_mangle.clone());
        assert_eq!(
            out,
            r#"function card(a){var b=a.i(1);a.s(["Card",function({title:a,count:c}){let[d,e]=(0,b.useState)(!1);return(0,b.jsx)("div",{onClick:()=>e(!d),children:[a,c]})}])}"#
        );

        let out = minify_script(list, true, fixed_mangle.clone());
        assert_eq!(
            out,
            r#"function list(a){var b=a.i(1);a.s(["List",function({items:a,label:c}){let[d,e]=(0,b.useState)(null);return(0,b.jsx)("ul",{"aria-label":c,children:a.map(a=>(0,b.jsx)("li",{onClick:()=>e(a),children:a}))})}])}"#
        );

        let out = minify_script(card, true, default_mangle.clone());
        assert_eq!(
            out,
            r#"function card(n){var c=n.i(1);n.s(["Card",function({title:n,count:i}){let[r,t]=(0,c.useState)(!1);return(0,c.jsx)("div",{onClick:()=>t(!r),children:[n,i]})}])}"#
        );

        let out = minify_script(list, true, default_mangle);
        assert_eq!(
            out,
            r#"function list(i){var l=i.i(1);i.s(["List",function({items:i,label:n}){let[t,s]=(0,l.useState)(null);return(0,l.jsx)("ul",{"aria-label":n,children:i.map(i=>(0,l.jsx)("li",{onClick:()=>s(i),children:i}))})}])}"#
        );

        let out = minify_script(
            "function f(first, second) { return first + second; }",
            false,
            fixed_reserved,
        );
        assert_eq!(out, "function f(b,c){return b+c}");

        let params: Vec<String> = (0..55).map(|i| format!("p{i}")).collect();
        let many = format!(
            "function fn_({}) {{ return [{}]; }}",
            params.join(","),
            params.join(",")
        );
        let out = minify_script(&many, false, fixed_mangle);
        assert!(out.starts_with("function fn_(a,b,c,"));
        assert!(out.contains(",$,_,aa)"));
    }
}
