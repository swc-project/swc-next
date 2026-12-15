use std::{
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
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

            #[inline]
            #[allow(dead_code)]
            pub(crate) const fn rebrand<U>(self) -> $name<U> {
                $name::new(self.start, self.end)
            }

            #[inline]
            #[allow(dead_code)]
            pub(crate) const fn raw(self) -> u64 {
                self.start as u64 | ((self.end as u64) << 32)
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
}

impl<B> From<AstUtf8<B>> for AstWtf8<B> {
    #[inline]
    fn from(value: AstUtf8<B>) -> Self {
        Self::new(value.start, value.end)
    }
}
