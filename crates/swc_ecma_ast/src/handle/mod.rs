mod extra_data;
mod node;
mod semantic;
mod string;
mod sub_range;

pub use extra_data::ExtraDataId;
pub use node::*;
pub use semantic::{ReferenceId, ScopeId, SymbolId};
pub use string::{AstUtf8, AstWtf8};
pub use sub_range::*;

#[macro_export]
macro_rules! define_optional_index_type {
    ($name:ident, $index_type:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u32);

        impl swc_next_allocator::Idx for $name {
            const MAX: usize = (u32::MAX - 1) as usize;

            unsafe fn from_usize_unchecked(idx: usize) -> Self {
                Self(idx as u32)
            }

            fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl From<$index_type> for $name {
            fn from(value: $index_type) -> Self {
                Self(value.0)
            }
        }

        impl $name {
            pub fn none() -> Self {
                Self(u32::MAX)
            }

            pub fn to_option(self) -> Option<$index_type> {
                if self.0 == u32::MAX {
                    return None;
                }

                Some($index_type(self.0))
            }

            pub fn map<U, F>(self, f: F) -> Option<U>
            where
                F: FnOnce($index_type) -> U,
            {
                if self.0 == u32::MAX {
                    return None;
                }

                Some(f($index_type(self.0)))
            }
        }
    };
}

// Restrict AST handles and node-list entries to supported types.
pub(crate) mod sealed {
    pub trait AstNode {}

    pub trait SubRangeNode {}
}
