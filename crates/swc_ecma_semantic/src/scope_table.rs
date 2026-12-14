//! Compact arena-backed per-scope binding table with 19-byte inline keys.
//!
//! Over 94-100% of JavaScript and TypeScript identifiers are at most 19 bytes
//! long. Storing both the key (inline up to 19 bytes, or a source-slice
//! pointer for longer names) and [`SymbolId`] inside a single 24-byte
//! [`ScopeEntry`] keeps the exact same bucket size as `(&[u8], SymbolId)`
//! while eliminating `memcmp` calls and random source-buffer cache misses
//! during binding insertion, rehashing, and reference resolution.

use std::{
    fmt,
    hash::BuildHasher,
    marker::PhantomData,
    mem::{offset_of, size_of},
    slice,
};

use rustc_hash::FxBuildHasher;
use swc_next_allocator::{
    Allocator,
    hash_table::{Entry as TableEntry, HashTable as ArenaHashTable, Iter as TableIter},
};
use swc_next_ecma_ast::SymbolId;

const K: u64 = 0xf135_7aea_2e62_a9c5;
const HEAP_TAG: u32 = 1u32 << 31;

#[repr(C)]
#[derive(Clone, Copy)]
struct InlineEntry {
    w0: u64,
    w1: u64,
    /// Low 24 bits hold bytes `16..len` (zero-padded, LE); bits `24..31` hold
    /// `len` (`0..=19`). Bit 31 is always `0`.
    w2: u32,
    symbol: SymbolId,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HeapEntry<'a> {
    ptr: *const u8,
    /// `u64` ensures offset 8 on both 32-bit and 64-bit targets so `tag` sits
    /// at offset 16 and `symbol` at offset 20, matching `InlineEntry`.
    len: u64,
    /// Always `HEAP_TAG` (`1 << 31`).
    tag: u32,
    symbol: SymbolId,
    _marker: PhantomData<&'a [u8]>,
}

/// A 24-byte `(identifier, SymbolId)` entry stored inside [`ScopeMap`].
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union ScopeEntry<'a> {
    inline: InlineEntry,
    heap: HeapEntry<'a>,
}

const _: () = {
    assert!(size_of::<ScopeEntry<'_>>() == 24);
    assert!(offset_of!(InlineEntry, w2) == 16);
    assert!(offset_of!(HeapEntry<'_>, tag) == 16);
    assert!(offset_of!(InlineEntry, symbol) == 20);
    assert!(offset_of!(HeapEntry<'_>, symbol) == 20);
    assert!(!std::mem::needs_drop::<ScopeEntry<'_>>());
};

#[inline(always)]
fn mix_final(x: u64) -> u64 {
    let h = x.wrapping_mul(K);
    // Fold upper multiplied bits back into the low bits used for hashbrown's
    // bucket index while keeping all high-entropy bits in the top-7-bit `h2`.
    h ^ (h >> 32)
}

#[inline(always)]
fn hash_inline_short(w0: u64, len: u64) -> u64 {
    mix_final(w0 ^ len)
}

#[inline(always)]
fn hash_inline_mid(w0: u64, w1: u64, len: u64) -> u64 {
    mix_final(w0.wrapping_mul(K) ^ w1 ^ len)
}

#[inline(always)]
fn hash_inline_long(w0: u64, w1: u64, w2: u32) -> u64 {
    mix_final((w0.wrapping_mul(K) ^ w1).wrapping_mul(K) ^ u64::from(w2))
}

/// Pre-packed, pre-hashed lookup query for probing [`ScopeMap`] without
/// requiring arena lifetime `'a`.
#[derive(Clone, Copy)]
pub(crate) struct NameQuery<'b> {
    pub(crate) hash: u64,
    pub(crate) w0: u64,
    pub(crate) w1: u64,
    /// When `bytes.len() <= 19`, holds `InlineEntry::w2` (bit 31 == 0).
    /// Otherwise holds `HEAP_TAG` (bit 31 == 1).
    pub(crate) w2: u32,
    pub(crate) bytes: &'b [u8],
}

impl<'b> NameQuery<'b> {
    #[inline(always)]
    pub(crate) fn new(bytes: &'b [u8]) -> Self {
        let len = bytes.len();
        if len <= 8 {
            let w0 = if len >= 4 {
                let lo = u64::from(u32::from_le_bytes(bytes[0..4].try_into().unwrap()));
                let hi = u64::from(u32::from_le_bytes(bytes[len - 4..len].try_into().unwrap()));
                lo | (hi << ((len - 4) * 8))
            } else if len > 0 {
                u64::from(bytes[0])
                    | (u64::from(bytes[len >> 1]) << ((len >> 1) * 8))
                    | (u64::from(bytes[len - 1]) << ((len - 1) * 8))
            } else {
                0
            };
            let w2 = (len as u32) << 24;
            let hash = hash_inline_short(w0, len as u64);
            return Self {
                hash,
                w0,
                w1: 0,
                w2,
                bytes,
            };
        }
        if len <= 16 {
            let w0 = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
            let hi = u64::from_le_bytes(bytes[len - 8..len].try_into().unwrap());
            let w1 = hi >> ((16 - len) * 8);
            let w2 = (len as u32) << 24;
            let hash = hash_inline_mid(w0, w1, len as u64);
            return Self {
                hash,
                w0,
                w1,
                w2,
                bytes,
            };
        }
        if len <= 19 {
            let w0 = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
            let w1 = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            let tail =
                u32::from_le_bytes(bytes[len - 4..len].try_into().unwrap()) >> ((20 - len) * 8);
            let w2 = tail | ((len as u32) << 24);
            let hash = hash_inline_long(w0, w1, w2);
            return Self {
                hash,
                w0,
                w1,
                w2,
                bytes,
            };
        }
        let hash = FxBuildHasher.hash_one(bytes);
        Self {
            hash,
            w0: 0,
            w1: 0,
            w2: HEAP_TAG,
            bytes,
        }
    }

    #[inline(always)]
    pub(crate) fn is_inline(self) -> bool {
        (self.w2 as i32) >= 0
    }

    #[inline(always)]
    pub(crate) fn into_entry<'a>(self, arena_bytes: &'a [u8], symbol: SymbolId) -> ScopeEntry<'a> {
        if self.is_inline() {
            ScopeEntry {
                inline: InlineEntry {
                    w0: self.w0,
                    w1: self.w1,
                    w2: self.w2,
                    symbol,
                },
            }
        } else {
            debug_assert_eq!(arena_bytes.len(), self.bytes.len());
            ScopeEntry {
                heap: HeapEntry {
                    ptr: arena_bytes.as_ptr(),
                    len: arena_bytes.len() as u64,
                    tag: HEAP_TAG,
                    symbol,
                    _marker: PhantomData,
                },
            }
        }
    }
}

impl<'a> ScopeEntry<'a> {
    #[inline(always)]
    pub(crate) fn symbol(&self) -> SymbolId {
        // SAFETY: Both union variants store `SymbolId` at offset 20.
        unsafe { self.inline.symbol }
    }

    #[inline(always)]
    pub(crate) fn symbol_mut(&mut self) -> &mut SymbolId {
        // SAFETY: Both union variants store `SymbolId` at offset 20.
        unsafe { &mut self.inline.symbol }
    }

    #[inline(always)]
    fn tag_word(&self) -> u32 {
        // SAFETY: Both union variants store a `u32` tag word at offset 16.
        unsafe { self.inline.w2 }
    }

    #[inline(always)]
    fn is_inline(&self) -> bool {
        (self.tag_word() as i32) >= 0
    }

    #[inline(always)]
    fn heap_slice(&self) -> &'a [u8] {
        debug_assert!(!self.is_inline());
        // SAFETY: Bit 31 is 1, so `self.heap` holds a valid `&'a [u8]` slice.
        unsafe { slice::from_raw_parts(self.heap.ptr, self.heap.len as usize) }
    }

    #[inline(always)]
    fn hash_value(&self) -> u64 {
        let w2 = self.tag_word();
        if (w2 as i32) >= 0 {
            // SAFETY: Bit 31 is 0, so `self.inline` is active.
            let (w0, w1) = unsafe { (self.inline.w0, self.inline.w1) };
            let len = w2 >> 24;
            if len <= 8 {
                hash_inline_short(w0, u64::from(len))
            } else if len <= 16 {
                hash_inline_mid(w0, w1, u64::from(len))
            } else {
                hash_inline_long(w0, w1, w2)
            }
        } else {
            FxBuildHasher.hash_one(self.heap_slice())
        }
    }

    #[inline(always)]
    fn eq_inline(&self, w0: u64, w1: u64, w2: u32) -> bool {
        // Checking `w2` first rejects any heap entry (bit 31 == 1) as well as
        // any inline entry with a different length or tail bytes.
        // SAFETY: `tag_word()` reads offset 16 (valid for both variants). When
        // it equals `w2` (which has bit 31 == 0), `self.inline` is active.
        unsafe { self.inline.w2 == w2 && self.inline.w0 == w0 && self.inline.w1 == w1 }
    }

    #[inline(always)]
    fn eq_heap(&self, bytes: &[u8]) -> bool {
        if self.tag_word() != HEAP_TAG {
            return false;
        }
        // SAFETY: `tag_word() == HEAP_TAG`, so `self.heap` is active.
        let len = unsafe { self.heap.len as usize };
        if len != bytes.len() {
            return false;
        }
        long_bytes_eq(self.heap_slice(), bytes)
    }

    #[inline(always)]
    fn eq_entry_name(&self, other: &Self) -> bool {
        let w2 = self.tag_word();
        if w2 != other.tag_word() {
            return false;
        }
        if (w2 as i32) >= 0 {
            // SAFETY: Both entries have bit 31 == 0 (`inline`).
            unsafe { self.inline.w0 == other.inline.w0 && self.inline.w1 == other.inline.w1 }
        } else {
            let a = self.heap_slice();
            let b = other.heap_slice();
            a.len() == b.len() && long_bytes_eq(a, b)
        }
    }
}

/// Compares two long (`>= 20`-byte) slices of equal length without calling
/// `memcmp` for common 20..=32-byte identifiers.
#[inline(always)]
fn long_bytes_eq(a: &[u8], b: &[u8]) -> bool {
    #[inline(always)]
    fn u64_at(bytes: &[u8], at: usize) -> u64 {
        u64::from_ne_bytes(bytes[at..at + 8].try_into().unwrap())
    }
    let len = a.len();
    debug_assert_eq!(len, b.len());
    debug_assert!(len >= 20);
    if len <= 32 {
        u64_at(a, 0) == u64_at(b, 0)
            && u64_at(a, 8) == u64_at(b, 8)
            && u64_at(a, len - 16) == u64_at(b, len - 16)
            && u64_at(a, len - 8) == u64_at(b, len - 8)
    } else {
        a == b
    }
}

impl fmt::Debug for ScopeEntry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_inline() {
            // SAFETY: Bit 31 is 0 (`inline`).
            let entry = unsafe { self.inline };
            let len = (entry.w2 >> 24) as usize;
            let mut buf = [0u8; 20];
            buf[0..8].copy_from_slice(&entry.w0.to_le_bytes());
            buf[8..16].copy_from_slice(&entry.w1.to_le_bytes());
            buf[16..20].copy_from_slice(&entry.w2.to_le_bytes());
            f.debug_tuple("ScopeEntry")
                .field(&&buf[..len])
                .field(&entry.symbol)
                .finish()
        } else {
            f.debug_tuple("ScopeEntry")
                .field(&self.heap_slice())
                .field(&self.symbol())
                .finish()
        }
    }
}

/// Arena-allocated per-scope binding table mapping identifier names to
/// [`SymbolId`]s.
#[derive(Debug)]
pub(crate) struct ScopeMap<'a> {
    table: ArenaHashTable<'a, ScopeEntry<'a>>,
}

impl<'a> ScopeMap<'a> {
    #[inline(always)]
    pub(crate) const fn new_in(allocator: &'a Allocator) -> Self {
        Self {
            table: ArenaHashTable::new_in(allocator),
        }
    }

    #[inline(always)]
    pub(crate) fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    #[inline(always)]
    pub(crate) fn reserve(&mut self, additional: usize) {
        self.table.reserve(additional, ScopeEntry::hash_value);
    }

    #[inline(always)]
    pub(crate) fn get(&self, name: &[u8]) -> Option<SymbolId> {
        if self.table.is_empty() {
            return None;
        }
        let query = NameQuery::new(name);
        self.get_query(&query)
    }

    #[inline(always)]
    pub(crate) fn get_query(&self, query: &NameQuery<'_>) -> Option<SymbolId> {
        if self.table.is_empty() {
            return None;
        }
        if query.is_inline() {
            self.get_inline(query.hash, query.w0, query.w1, query.w2)
        } else {
            self.get_heap(query.hash, query.bytes)
        }
    }

    #[inline(always)]
    pub(crate) fn get_inline(&self, hash: u64, w0: u64, w1: u64, w2: u32) -> Option<SymbolId> {
        self.table
            .find(hash, |entry| entry.eq_inline(w0, w1, w2))
            .map(ScopeEntry::symbol)
    }

    #[inline(always)]
    pub(crate) fn get_heap(&self, hash: u64, name: &[u8]) -> Option<SymbolId> {
        self.table
            .find(hash, |entry| entry.eq_heap(name))
            .map(ScopeEntry::symbol)
    }

    #[inline(always)]
    pub(crate) fn get_by_entry(&self, target: &ScopeEntry<'_>) -> Option<SymbolId> {
        if self.table.is_empty() {
            return None;
        }
        let hash = target.hash_value();
        self.table
            .find(hash, |entry| entry.eq_entry_name(target))
            .map(ScopeEntry::symbol)
    }

    #[inline]
    pub(crate) fn insert(&mut self, name: &'a [u8], symbol: SymbolId) {
        let query = NameQuery::new(name);
        match self.entry_with_query(query) {
            TableEntry::Occupied(mut occupied) => {
                *occupied.get_mut().symbol_mut() = symbol;
            }
            TableEntry::Vacant(vacant) => {
                vacant.insert(query.into_entry(name, symbol));
            }
        }
    }

    #[inline(always)]
    pub(crate) fn entry_with_query(
        &mut self,
        query: NameQuery<'_>,
    ) -> TableEntry<'_, ScopeEntry<'a>, &'a Allocator> {
        if query.is_inline() {
            let (w0, w1, w2) = (query.w0, query.w1, query.w2);
            self.table.entry(
                query.hash,
                |entry| entry.eq_inline(w0, w1, w2),
                ScopeEntry::hash_value,
            )
        } else {
            let bytes = query.bytes;
            self.table.entry(
                query.hash,
                |entry| entry.eq_heap(bytes),
                ScopeEntry::hash_value,
            )
        }
    }

    #[inline(always)]
    pub(crate) fn iter(&self) -> TableIter<'_, ScopeEntry<'a>> {
        self.table.iter()
    }

    #[inline(always)]
    pub(crate) fn values(&self) -> ScopeMapValues<'_> {
        ScopeMapValues {
            inner: self.table.iter(),
        }
    }
}

pub(crate) struct ScopeMapValues<'a> {
    inner: TableIter<'a, ScopeEntry<'a>>,
}

impl Iterator for ScopeMapValues<'_> {
    type Item = SymbolId;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(ScopeEntry::symbol)
    }

    #[inline(always)]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl ExactSizeIterator for ScopeMapValues<'_> {
    #[inline(always)]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl std::iter::FusedIterator for ScopeMapValues<'_> {}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::SymbolId;

    use super::{NameQuery, ScopeEntry, ScopeMap};

    #[test]
    fn scope_map_inline_and_heap_roundtrip() {
        let base: Vec<u8> = (b'a'..=b'z').chain(b'A'..=b'Z').collect();
        let allocator = Allocator::new();
        let mut map = ScopeMap::new_in(&allocator);

        for len in 0..=base.len() {
            let name = &base[..len];
            let sym = SymbolId::from_usize(len);
            let query = NameQuery::new(name);
            assert_eq!(query.is_inline(), len <= 19);
            let entry = query.into_entry(name, sym);
            assert_eq!(entry.hash_value(), query.hash);
            map.insert(name, sym);
        }

        // Force multiple rehashes and verify every length still matches.
        for len in 0..=base.len() {
            let name = &base[..len];
            let expected = SymbolId::from_usize(len);
            assert_eq!(map.get(name), Some(expected));
            let query = NameQuery::new(name);
            assert_eq!(map.get_query(&query), Some(expected));

            // Single-byte mutation must never match.
            let mut mutated = name.to_vec();
            for pos in 0..len {
                mutated[pos] = b'_';
                assert_eq!(map.get(&mutated), None);
                mutated[pos] = name[pos];
            }
        }

        // Verify entry-to-entry lookup across maps.
        let mut other = ScopeMap::new_in(&allocator);
        for len in [0, 1, 3, 4, 7, 8, 9, 15, 16, 17, 19, 20, 32] {
            let name = &base[..len];
            other.insert(name, SymbolId::from_usize(len + 100));
        }
        for entry in map.iter() {
            let entry: &ScopeEntry<'_> = entry;
            let got = other.get_by_entry(entry);
            let idx = entry.symbol().index();
            if [0, 1, 3, 4, 7, 8, 9, 15, 16, 17, 19, 20, 32].contains(&idx) {
                assert_eq!(got, Some(SymbolId::from_usize(idx + 100)));
            } else {
                assert_eq!(got, None);
            }
        }
    }
}
