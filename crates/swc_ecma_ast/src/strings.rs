use std::{
    fmt,
    hash::{BuildHasher, Hash, Hasher},
    marker::PhantomData,
};

use swc_next_allocator::{
    Allocator,
    hash_table::{Entry, FxBuildHasher, HashTable as ArenaHashTable},
    vec::ArenaVec,
    wtf8::Wtf8,
};

use crate::brand::Brand;

macro_rules! define_ast_string {
    ($name:ident) => {
        #[repr(C)]
        pub struct $name<B = Brand<'static>> {
            pub(crate) start: u32,
            pub(crate) end: u32,
            _brand: PhantomData<fn(B) -> B>,
        }

        impl<B> Clone for $name<B> {
            #[inline(always)]
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<B> Copy for $name<B> {}

        impl<B> PartialEq for $name<B> {
            #[inline(always)]
            fn eq(&self, other: &Self) -> bool {
                self.start == other.start && self.end == other.end
            }
        }

        impl<B> Eq for $name<B> {}

        impl<B> Hash for $name<B> {
            #[inline(always)]
            fn hash<H: Hasher>(&self, state: &mut H) {
                (u64::from(self.start) | (u64::from(self.end) << 32)).hash(state);
            }
        }

        impl<B> fmt::Debug for $name<B> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("start", &self.start)
                    .field("end", &self.end)
                    .finish()
            }
        }

        impl<B> Default for $name<B> {
            #[inline]
            fn default() -> Self {
                Self::EMPTY
            }
        }

        impl<B> $name<B> {
            pub const EMPTY: Self = Self {
                start: 0,
                end: 0,
                _brand: PhantomData,
            };

            #[inline]
            pub(crate) const fn new(start: u32, end: u32) -> Self {
                Self {
                    start,
                    end,
                    _brand: PhantomData,
                }
            }

            #[inline]
            pub const fn len(self) -> u32 {
                debug_assert!(self.end >= self.start);
                self.end - self.start
            }

            #[inline]
            pub const fn is_empty(self) -> bool {
                self.start == self.end
            }

            #[inline]
            pub(crate) const fn rebrand<U>(self) -> $name<U> {
                $name::new(self.start, self.end)
            }
        }

        impl $name<Brand<'static>> {
            /// Returns a string handle for the given source range.
            ///
            /// # Safety
            ///
            /// `start <= end <= source.len()` must hold, and both offsets must
            /// be UTF-8 character boundaries. The handle must only be used with
            /// an AST whose source is `source`.
            #[inline]
            pub unsafe fn from_source_range(source: &str, start: u32, end: u32) -> Self {
                debug_assert!(source.get(start as usize..end as usize).is_some());
                Self::new(start, end)
            }
        }
    };
}

define_ast_string!(AstUtf8);
define_ast_string!(AstWtf8);

#[allow(dead_code)]
impl<B> AstUtf8<B> {
    #[inline]
    pub(crate) const fn from_raw(raw: u64) -> Self {
        Self::new(raw as u32, (raw >> 32) as u32)
    }

    #[inline]
    pub(crate) const fn raw(self) -> u64 {
        self.start as u64 | ((self.end as u64) << 32)
    }
}

impl<B> From<AstUtf8<B>> for AstWtf8<B> {
    #[inline]
    fn from(value: AstUtf8<B>) -> Self {
        Self::new(value.start, value.end)
    }
}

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

    #[inline]
    fn get_bytes(&self, start: u32, end: u32) -> &'a [u8] {
        debug_assert!(end >= start);
        let len = (end - start) as usize;
        let source_len = self.source.len() as u32;
        let ptr = if end <= source_len {
            // SAFETY: Ast's handle invariants guarantee `start <= end <= source_len`.
            // This branch also covers `EMPTY` (`0..0`, even when `source` is empty)
            // and empty source slices (`source_len..source_len`).
            unsafe { self.source.as_ptr().add(start as usize) }
        } else {
            debug_assert!(start >= source_len);
            let extra_start = (start - source_len) as usize;
            debug_assert!(extra_start + len <= self.extra.len());
            // SAFETY: Ast's handle invariants guarantee an ordered, in-bounds range
            // within `self.extra`. `extra` is private and only appended to, so existing
            // bytes are never changed. ArenaVec's RawVec allocates and copies when
            // growing, without freeing the old buffer; dropping it does not free the
            // buffer either. Thus this allocation and its bytes remain valid for the
            // allocator's lifetime, even after StringPool is dropped or grows. Use the
            // raw buffer pointer so this reference is not derived from a temporary
            // slice borrow of the vector.
            unsafe { self.extra.as_ptr().add(extra_start) }
        };
        // SAFETY: `ptr` points to `len` valid, immutable bytes for lifetime `'a`.
        unsafe { std::slice::from_raw_parts(ptr, len) }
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
        let hash = FxBuildHasher.hash_one(text);
        let extra = &self.extra;
        match self.dedup.entry(
            hash,
            |&(extra_start, extra_end)| {
                debug_assert!(extra_start <= extra_end && extra_end as usize <= extra.len());
                // SAFETY: `dedup` only stores ranges previously appended to `self.extra`.
                unsafe { extra.get_unchecked(extra_start as usize..extra_end as usize) == text }
            },
            |&(extra_start, extra_end)| {
                debug_assert!(extra_start <= extra_end && extra_end as usize <= extra.len());
                // SAFETY: `dedup` only stores ranges previously appended to `self.extra`.
                let slice =
                    unsafe { extra.get_unchecked(extra_start as usize..extra_end as usize) };
                FxBuildHasher.hash_one(slice)
            },
        ) {
            Entry::Occupied(entry) => {
                let (extra_start, extra_end) = *entry.get();
                let source_len = self.source.len() as u32;
                (source_len + extra_start, source_len + extra_end)
            }
            Entry::Vacant(entry) => {
                let extra_start = self.extra.len();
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
        assert_eq!(ast.get_utf8(AstUtf8::EMPTY), "");
        assert_eq!(ast.get_wtf8(AstWtf8::EMPTY).as_bytes(), b"");
        // SAFETY: `6..6` is an empty range at the end of `"source"`.
        let tail_empty = unsafe { AstUtf8::from_source_range("source", 6, 6) };
        assert_eq!(ast.get_utf8(tail_empty), "");

        // SAFETY: Only `EMPTY` handles are read from this AST.
        let empty_ast = unsafe { Ast::new("", &allocator) };
        assert_eq!(empty_ast.get_utf8(AstUtf8::EMPTY), "");
        assert_eq!(empty_ast.get_wtf8(AstWtf8::EMPTY).as_bytes(), b"");
    }
}
