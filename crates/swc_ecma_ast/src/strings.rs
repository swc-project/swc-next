use std::{
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
};

use swc_next_allocator::{Allocator, hash_map::HashMap as ArenaHashMap, vec::ArenaVec, wtf8::Wtf8};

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
                self.start.hash(state);
                self.end.hash(state);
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

            #[allow(dead_code)]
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
    allocator: &'a Allocator,
    pub(crate) source: &'a str,
    extra: ArenaVec<'a, u8>,
    dedup: ArenaHashMap<'a, ArenaVec<'a, u8>, (u32, u32)>,
}

impl<'a> StringPool<'a> {
    pub fn new_in(allocator: &'a Allocator, source: &'a str) -> Self {
        assert!(source.len() <= u32::MAX as usize);
        Self {
            source,
            allocator,
            extra: ArenaVec::new_in(allocator),
            dedup: ArenaHashMap::new_in(allocator),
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
            // ArenaVec's RawVec allocates and copies when growing, without
            // freeing the old buffer; dropping it does not free the buffer either.
            // Thus this allocation and its bytes remain valid for the allocator's
            // lifetime, even after StringPool is dropped or grows. Use the raw
            // buffer pointer so this reference is not derived from a temporary
            // slice borrow of the vector.
            unsafe { std::slice::from_raw_parts(self.extra.as_ptr().add(start), end - start) }
        }
    }

    #[cfg(target_endian = "big")]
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
        self.extra = unsafe { ArenaVec::from_borrowed_slice_in(bytes, self.allocator) };
    }

    pub(crate) fn extra_bytes(&self) -> &[u8] {
        &self.extra
    }

    #[cfg(feature = "internal_ffi2")]
    pub(crate) fn extend_extra(&mut self, bytes: &[u8]) {
        self.extra.extend_from_slice(bytes);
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
        if let Some(&id) = self.dedup.get(text) {
            return id;
        }
        let start = self
            .source
            .len()
            .checked_add(self.extra.len())
            .expect("string pool offset overflow");
        let end = start
            .checked_add(text.len())
            .expect("string pool offset overflow");
        assert!(end <= u32::MAX as usize, "string pool exceeds u32 range");
        self.extra.extend_from_slice(text);

        let id = (start as u32, end as u32);
        let mut key = ArenaVec::with_capacity_in(text.len(), self.allocator);
        key.extend_from_slice(text);
        self.dedup.insert(key, id);
        id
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
}
