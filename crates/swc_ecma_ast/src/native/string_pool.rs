use std::hash::BuildHasher;

use swc_next_allocator::{
    Allocator,
    hash_table::{Entry, FxBuildHasher, HashTable as ArenaHashTable},
    vec::ArenaVec,
    wtf8::Wtf8,
};

use crate::{AstUtf8, AstWtf8};

pub(crate) struct StringPool<'a> {
    pub(crate) source: &'a str,
    extra: ArenaVec<'a, u8>,
    dedup: ArenaHashTable<'a, (u32, u32)>,
}

impl<'a> StringPool<'a> {
    pub fn new_in(allocator: &'a Allocator, source: &'a str) -> Self {
        assert!(source.len() <= u32::MAX as usize);
        Self {
            source,
            extra: ArenaVec::new_in(allocator),
            dedup: ArenaHashTable::new_in(allocator),
        }
    }

    #[cfg(feature = "internal_repr")]
    pub(crate) fn with_raw_extra(
        allocator: &'a Allocator,
        source: &'a str,
        extra: ArenaVec<'a, u8>,
    ) -> Self {
        assert!(source.len() <= u32::MAX as usize);
        Self {
            source,
            extra,
            dedup: ArenaHashTable::new_in(allocator),
        }
    }

    #[cfg(feature = "internal_repr")]
    pub(crate) fn extra_ptr(&self) -> *const u8 {
        self.extra.as_ptr()
    }

    #[cfg(feature = "internal_repr")]
    pub(crate) fn extra_capacity(&self) -> usize {
        self.extra.capacity()
    }

    #[cfg(feature = "internal_repr")]
    pub(crate) fn set_source(&mut self, source: &'a str) {
        assert!(source.len() <= u32::MAX as usize);
        self.source = source;
    }

    /// # Safety
    ///
    /// Every byte in `0..len` must be initialized.
    #[cfg(feature = "internal_repr")]
    pub(crate) unsafe fn set_extra_len(&mut self, len: usize) {
        unsafe { self.extra.set_len(len) };
    }

    #[inline]
    pub fn get_utf8<B>(&self, id: AstUtf8<B>) -> &'a str {
        // SAFETY: `AstUtf8` is guaranteed to reference valid UTF-8.
        unsafe { std::str::from_utf8_unchecked(self.get_bytes(id.start, id.end)) }
    }

    #[inline]
    pub fn get_wtf8<B>(&self, id: AstWtf8<B>) -> &'a Wtf8 {
        // SAFETY: `AstWtf8` is guaranteed to reference valid WTF-8.
        unsafe { Wtf8::from_bytes_unchecked(self.get_bytes(id.start, id.end)) }
    }

    /// Returns the string bytes at `[start, end)` with the cold `extra` pool
    /// path outlined so callers only inline the common `source` slice lookup.
    #[inline(always)]
    pub(crate) fn get_bytes_fast(&self, start: u32, end: u32) -> &'a [u8] {
        debug_assert!(end >= start);
        let source_len = self.source.len() as u32;
        if start < source_len {
            debug_assert!(end <= source_len);
            // SAFETY: Ast's handle invariants guarantee an ordered, in-bounds
            // range within this source.
            unsafe {
                self.source
                    .as_bytes()
                    .get_unchecked(start as usize..end as usize)
            }
        } else {
            self.get_extra_bytes_cold(start - source_len, end - source_len)
        }
    }

    #[cold]
    #[inline(never)]
    fn get_extra_bytes_cold(&self, start: u32, end: u32) -> &'a [u8] {
        let start = start as usize;
        let end = end as usize;
        assert!(start <= end && end <= self.extra.len());
        // SAFETY: `start..end` is bounds-checked within `self.extra`; see `get_bytes`.
        unsafe { std::slice::from_raw_parts(self.extra.as_ptr().add(start), end - start) }
    }

    #[inline]
    fn get_bytes(&self, start: u32, end: u32) -> &'a [u8] {
        debug_assert!(end >= start);
        if start == end {
            return b"";
        }
        let source_len = self.source.len() as u32;
        if start < source_len {
            debug_assert!(end <= source_len);
            // SAFETY: Ast's handle invariants guarantee an ordered, in-bounds
            // range within this source.
            unsafe {
                self.source
                    .as_bytes()
                    .get_unchecked(start as usize..end as usize)
            }
        } else {
            let start = (start - source_len) as usize;
            let end = (end - source_len) as usize;
            assert!(start <= end && end <= self.extra.len());
            // SAFETY: The checked range contains initialized bytes. `extra` is
            // private and only appended to, so existing bytes are never changed.
            // The buffer allocates and copies when growing, keeping old bytes
            // alive in the backing arena even when the pool is dropped.
            // Thus this allocation and its bytes remain valid for the allocator's
            // lifetime, even after StringPool is dropped or grows. Use the raw
            // buffer pointer so this reference is not derived from a temporary
            // slice borrow of the vector.
            unsafe { std::slice::from_raw_parts(self.extra.as_ptr().add(start), end - start) }
        }
    }

    pub(crate) fn initialize_extra(&mut self, bytes: &[u8]) {
        assert!(self.extra.is_empty());
        self.extra.extend_from_slice_copy(bytes);
    }

    /// # Safety
    ///
    /// This pool must only be accessed immutably after initialization.
    #[cfg(target_endian = "little")]
    pub(crate) unsafe fn borrow_extra(&mut self, bytes: &'a [u8]) {
        assert!(self.extra.is_empty());
        // SAFETY: The caller prevents mutation of the borrowed storage.
        self.extra = unsafe { ArenaVec::from_borrowed_slice_in(bytes, self.extra.bump()) };
    }

    pub(crate) fn extra_bytes(&self) -> &[u8] {
        &self.extra
    }

    #[cfg(feature = "internal_repr")]
    pub(crate) fn replace_extra_bytes(&mut self, bytes: &[u8]) {
        if let Some(suffix) = bytes.strip_prefix(self.extra.as_slice()) {
            self.extra.extend_from_slice_copy(suffix);
        } else {
            // References previously returned by get_bytes may still be alive.
            let mut extra = ArenaVec::with_capacity_in(bytes.len(), self.extra.bump());
            extra.extend_from_slice_copy(bytes);
            self.extra = extra;
            self.dedup.clear();
        }
    }

    #[cfg(feature = "internal_ffi2")]
    pub(crate) fn extend_extra(&mut self, bytes: &[u8]) {
        self.extra.extend_from_slice_copy(bytes);
    }

    #[inline]
    pub fn add_utf8<B>(&mut self, text: &str) -> AstUtf8<B> {
        let (start, end) = self.add_bytes(text.as_bytes());
        AstUtf8::new(start, end)
    }

    #[inline]
    pub fn add_wtf8<B>(&mut self, text: &Wtf8) -> AstWtf8<B> {
        let (start, end) = self.add_bytes(text.as_bytes());
        AstWtf8::new(start, end)
    }

    fn add_bytes(&mut self, text: &[u8]) -> (u32, u32) {
        if text.is_empty() {
            return (0, 0);
        }
        self.add_bytes_nonempty(text)
    }

    #[inline(never)]
    pub(crate) fn add_bytes_nonempty(&mut self, text: &[u8]) -> (u32, u32) {
        let hash = FxBuildHasher.hash_one(text);
        let extra = &self.extra;
        match self.dedup.entry(
            hash,
            |&(extra_start, extra_end)| &extra[extra_start as usize..extra_end as usize] == text,
            |&(extra_start, extra_end)| {
                FxBuildHasher.hash_one(&extra[extra_start as usize..extra_end as usize])
            },
        ) {
            Entry::Occupied(entry) => {
                let (extra_start, extra_end) = *entry.get();
                let source_len = self.source.len() as u32;
                (source_len + extra_start, source_len + extra_end)
            }
            Entry::Vacant(entry) => {
                let extra_start = extra.len();
                let start = self
                    .source
                    .len()
                    .checked_add(extra_start)
                    .expect("string pool offset overflow");
                let end = start
                    .checked_add(text.len())
                    .expect("string pool offset overflow");
                assert!(end <= u32::MAX as usize, "string pool exceeds u32 range");
                self.extra.extend_from_slice_copy(text);
                let extra_end = self.extra.len();
                entry.insert((extra_start as u32, extra_end as u32));
                (start as u32, end as u32)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ast;

    #[test]
    fn string_lifetimes() {
        let allocator = Allocator::new();
        let (source, first, large, last, surrogate) = {
            let source = "source";
            // SAFETY: All handles used below belong to this AST and remain valid.
            let mut ast = unsafe { Ast::new(source, &allocator) };
            // SAFETY: The range covers the entire ASCII source.
            let source = ast.get_utf8(unsafe { AstUtf8::from_source_range(source, 0, 6) });
            let first = ast.add_utf8("first");
            let first = ast.get_utf8(first);
            let large = ast.add_utf8(&"x".repeat(4096));
            let large = ast.get_utf8(large);
            let copy = ast.add_utf8(first);
            assert_eq!(ast.get_utf8(copy), first);
            let prefix = ast.add_utf8(&first[..2]);
            assert_eq!(ast.get_utf8(prefix), "fi");
            assert_eq!(first, "first");
            assert_eq!(large.len(), 4096);

            // SAFETY: ED A0 80 encodes a lone high surrogate, valid in WTF-8.
            let surrogate = unsafe { Wtf8::from_bytes_unchecked(b"\xed\xa0\x80") };
            let surrogate = ast.add_wtf8(surrogate);
            let surrogate = ast.get_wtf8(surrogate);
            let larger = ast.add_utf8(&"y".repeat(16384));
            assert_eq!(ast.get_utf8(larger).len(), 16384);

            let last = ast.add_utf8("last");
            let last = ast.get_utf8(last);
            (source, first, large, last, surrogate)
        };
        assert_eq!(source, "source");
        assert_eq!(first, "first");
        assert_eq!(large.as_bytes()[4095], b'x');
        assert_eq!(last, "last");
        assert_eq!(surrogate.as_bytes(), b"\xed\xa0\x80");
    }

    #[test]
    fn string_dedup_across_growth() {
        const { assert!(!std::mem::needs_drop::<StringPool<'_>>()) };

        let allocator = Allocator::new();
        // SAFETY: All handles used below belong to this AST and remain valid.
        let mut ast = unsafe { Ast::new("source", &allocator) };

        let mut handles = Vec::new();
        for i in 0..128 {
            let value = format!("escaped_string_{i}");
            let handle = ast.add_utf8(&value);
            handles.push((value, handle));
        }
        let extra_len_after_insert = ast.strings.extra_bytes().len();

        for (value, expected) in &handles {
            let duplicate = ast.add_utf8(value);
            assert_eq!(duplicate, *expected);
            assert_eq!(ast.get_utf8(duplicate), value);
        }
        assert_eq!(ast.strings.extra_bytes().len(), extra_len_after_insert);
        assert_eq!(ast.add_utf8(""), AstUtf8::EMPTY);
    }
}
