//! Transformer-local string interner adapted from
//! [Ladybird's LibJS Rust parser interner][ladybird] (BSD-2-Clause).
//!
//! [ladybird]: https://github.com/LadybirdBrowser/ladybird/blob/c87319cd8b89404aff26d791fb6a2c8007fe1b65/Libraries/LibJS/Parser/Rust/src/intern.rs

use swc_next_allocator::{
    Allocator, CloneIn,
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::{Ast, AstUtf8, AstWtf8};

swc_next_allocator::define_nonmax_u32_index_type! {
    /// Canonical identifier for an interned byte sequence within one transformer run.
    pub(crate) struct StringId;
}

impl StringId {
    pub(crate) const EMPTY: Self = Self::from_usize(0);
}

#[derive(Clone, Copy)]
#[repr(C, align(32))]
struct ShortRow {
    k0: u64,
    k1: u64,
    id: Option<StringId>,
}

const EMPTY_SHORT_ROW: ShortRow = ShortRow {
    k0: 0,
    k1: 0,
    id: None,
};

#[derive(Clone, Copy)]
struct LongRow {
    hash: u64,
    id: Option<StringId>,
}

const EMPTY_LONG_ROW: LongRow = LongRow { hash: 0, id: None };

#[inline(always)]
fn hash_key(k0: u64, k1: u64) -> u64 {
    (k0 ^ k1.rotate_left(29)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ k1.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut h = bytes.len() as u64;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for chunk in chunks {
        h = (h ^ u64::from_le_bytes(*chunk)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 29;
    }
    for &b in remainder {
        h = (h ^ u64::from(b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    h ^ (h >> 32)
}

/// Packs a non-empty slice of at most 16 bytes (not ending in NUL) into two
/// little-endian words, allowing inline key comparison without dereferencing text.
#[inline(always)]
fn key_from_bytes(bytes: &[u8]) -> (u64, u64) {
    let word_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let half_word_at =
        |at: usize| u64::from(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()));
    let length = bytes.len();
    match length {
        1..=3 => {
            let (middle, last) = (length / 2, length - 1);
            let word = u64::from(bytes[0]) | (u64::from(bytes[middle]) << (middle * 8));
            (word | (u64::from(bytes[last]) << (last * 8)), 0)
        }
        4..=7 => (
            half_word_at(0) | (half_word_at(length - 4) << ((length - 4) * 8)),
            0,
        ),
        8 => (word_at(0), 0),
        _ => (word_at(0), word_at(length - 8) >> ((16 - length) * 8)),
    }
}

/// Transformer-local string interner shared across passes on one AST.
///
/// Uses Ladybird-style 1-byte direct table + inline 16-byte `(k0, k1)` rows
/// sized to unique identifiers (not total AST occurrences), with zero-copy
/// storage of AST-backed `&'a [u8]` slices.
pub(crate) struct StringInterner<'a> {
    allocator: &'a Allocator,
    source_len: usize,
    initialized: bool,
    one_byte: [Option<StringId>; 256],
    short_rows: ArenaVec<'a, ShortRow>,
    short_shift: u32,
    short_count: u32,
    long_rows: ArenaVec<'a, LongRow>,
    long_count: u32,
    entries: ArenaIndexVec<'a, StringId, &'a [u8]>,
}

impl<'a> StringInterner<'a> {
    pub(crate) fn new(allocator: &'a Allocator, source_len: usize) -> Self {
        Self {
            allocator,
            source_len,
            initialized: false,
            one_byte: [None; 256],
            short_rows: ArenaVec::new_in(allocator),
            short_shift: 0,
            short_count: 0,
            long_rows: ArenaVec::new_in(allocator),
            long_count: 0,
            entries: ArenaIndexVec::new_in(allocator),
        }
    }

    #[inline]
    fn ensure_init(&mut self) {
        if !self.initialized {
            self.init_tables();
        }
    }

    #[cold]
    #[inline(never)]
    fn init_tables(&mut self) {
        self.initialized = true;
        let short_cap = (self.source_len / 64)
            .clamp(1 << 6, 1 << 14)
            .next_power_of_two();
        let long_cap = (self.source_len / 512)
            .clamp(1 << 4, 1 << 10)
            .next_power_of_two();

        self.short_rows = alloc_filled(self.allocator, short_cap, EMPTY_SHORT_ROW);
        self.short_shift = 64 - short_cap.trailing_zeros();
        self.long_rows = alloc_filled(self.allocator, long_cap, EMPTY_LONG_ROW);

        self.entries = ArenaIndexVec::with_capacity_in(short_cap / 2, self.allocator);
        let empty = self.entries.push(b"");
        debug_assert_eq!(empty, StringId::EMPTY);
    }

    #[inline]
    pub(crate) fn intern_utf8(&mut self, ast: &Ast<'a>, handle: AstUtf8) -> StringId {
        if handle.is_empty() {
            return StringId::EMPTY;
        }
        self.ensure_init();
        self.intern_borrowed_initialized(ast.get_utf8(handle).as_bytes())
    }

    #[inline]
    pub(crate) fn intern_wtf8(&mut self, ast: &Ast<'a>, handle: AstWtf8) -> StringId {
        if handle.is_empty() {
            return StringId::EMPTY;
        }
        self.ensure_init();
        self.intern_borrowed_initialized(ast.get_wtf8(handle).as_bytes())
    }

    /// Interns a temporary byte slice, copying into the arena only on a miss.
    #[inline]
    pub(crate) fn intern_copy(&mut self, bytes: &[u8]) -> StringId {
        if bytes.is_empty() {
            return StringId::EMPTY;
        }
        self.ensure_init();
        if let Some(id) = self.lookup_bytes_initialized(bytes) {
            return id;
        }
        let copied = bytes.clone_in(self.allocator);
        self.intern_borrowed_initialized(copied)
    }

    /// Looks up `bytes` without inserting or allocating.
    #[inline]
    pub(crate) fn lookup_bytes(&self, bytes: &[u8]) -> Option<StringId> {
        if bytes.is_empty() {
            return Some(StringId::EMPTY);
        }
        if !self.initialized {
            return None;
        }
        self.lookup_bytes_initialized(bytes)
    }

    #[inline]
    fn lookup_bytes_initialized(&self, bytes: &[u8]) -> Option<StringId> {
        let len = bytes.len();
        if len == 1 {
            return self.one_byte[bytes[0] as usize];
        }
        if len <= 16 && bytes[len - 1] != 0 {
            let (k0, k1) = key_from_bytes(bytes);
            let mask = self.short_rows.len() - 1;
            let mut index = (hash_key(k0, k1) >> self.short_shift) as usize;
            loop {
                // SAFETY: `index` is masked to `short_rows.len() - 1`.
                let row = unsafe { *self.short_rows.get_unchecked(index) };
                let id = row.id?;
                if row.k0 == k0 && row.k1 == k1 {
                    return Some(id);
                }
                index = (index + 1) & mask;
            }
        }
        let hash = hash_bytes(bytes);
        let mask = self.long_rows.len() - 1;
        let mut index = hash as usize & mask;
        loop {
            let row = self.long_rows[index];
            let id = row.id?;
            if row.hash == hash && self.entries[id] == bytes {
                return Some(id);
            }
            index = (index + 1) & mask;
        }
    }

    #[inline]
    fn intern_borrowed_initialized(&mut self, bytes: &'a [u8]) -> StringId {
        let len = bytes.len();
        if len == 1 {
            let b = bytes[0] as usize;
            if let Some(id) = self.one_byte[b] {
                return id;
            }
            let id = self.entries.push(bytes);
            self.one_byte[b] = Some(id);
            return id;
        }
        if len <= 16 && bytes[len - 1] != 0 {
            let (k0, k1) = key_from_bytes(bytes);
            let mask = self.short_rows.len() - 1;
            let mut index = (hash_key(k0, k1) >> self.short_shift) as usize;
            loop {
                // SAFETY: `index` is masked to `short_rows.len() - 1`.
                let row = unsafe { *self.short_rows.get_unchecked(index) };
                match row.id {
                    None => {
                        let id = self.entries.push(bytes);
                        self.short_rows[index] = ShortRow {
                            k0,
                            k1,
                            id: Some(id),
                        };
                        self.short_count += 1;
                        if (self.short_count as usize) * 2 > self.short_rows.len() {
                            self.grow_short();
                        }
                        return id;
                    }
                    Some(id) if row.k0 == k0 && row.k1 == k1 => return id,
                    Some(_) => index = (index + 1) & mask,
                }
            }
        }
        self.intern_long(bytes)
    }

    #[cold]
    #[inline(never)]
    fn intern_long(&mut self, bytes: &'a [u8]) -> StringId {
        let hash = hash_bytes(bytes);
        let mask = self.long_rows.len() - 1;
        let mut index = hash as usize & mask;
        loop {
            let row = self.long_rows[index];
            match row.id {
                None => break,
                Some(id) if row.hash == hash && self.entries[id] == bytes => return id,
                Some(_) => index = (index + 1) & mask,
            }
        }
        let id = self.entries.push(bytes);
        self.long_rows[index] = LongRow { hash, id: Some(id) };
        self.long_count += 1;
        if (self.long_count as usize) * 2 > self.long_rows.len() {
            self.grow_long();
        }
        id
    }

    #[cold]
    #[inline(never)]
    fn grow_short(&mut self) {
        let new_len = self.short_rows.len() * 2;
        let old = std::mem::replace(
            &mut self.short_rows,
            alloc_filled(self.allocator, new_len, EMPTY_SHORT_ROW),
        );
        self.short_shift -= 1;
        let mask = new_len - 1;
        for &row in old.iter() {
            if row.id.is_none() {
                continue;
            }
            let mut index = (hash_key(row.k0, row.k1) >> self.short_shift) as usize;
            while self.short_rows[index].id.is_some() {
                index = (index + 1) & mask;
            }
            self.short_rows[index] = row;
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_long(&mut self) {
        let new_len = self.long_rows.len() * 2;
        let old = std::mem::replace(
            &mut self.long_rows,
            alloc_filled(self.allocator, new_len, EMPTY_LONG_ROW),
        );
        let mask = new_len - 1;
        for &row in old.iter() {
            if row.id.is_none() {
                continue;
            }
            let mut index = row.hash as usize & mask;
            while self.long_rows[index].id.is_some() {
                index = (index + 1) & mask;
            }
            self.long_rows[index] = row;
        }
    }
}

fn alloc_filled<'a, T: Copy>(allocator: &'a Allocator, len: usize, value: T) -> ArenaVec<'a, T> {
    let mut vec = ArenaVec::with_capacity_in(len, allocator);
    vec.resize(len, value);
    vec
}
