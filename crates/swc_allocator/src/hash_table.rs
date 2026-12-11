//! A hash table without `Drop` that stores data in an arena allocator.
//!
//! Just a thin wrapper around [`hashbrown::HashTable`], which disables the `Drop` implementation.

// All methods which just delegate to `hashbrown::HashTable` methods marked `#[inline(always)]`
#![expect(clippy::inline_always)]

use std::{
    fmt,
    mem::ManuallyDrop,
    ops::{Deref, DerefMut},
};

// Re-export additional types from `hashbrown` and `rustc_hash`
pub use hashbrown::{
    TryReserveError,
    hash_table::{
        AbsentEntry, Drain, Entry, ExtractIf, IntoIter, Iter, IterHash, IterHashMut, IterMut,
        OccupiedEntry, VacantEntry,
    },
};
pub use rustc_hash::FxBuildHasher;

use crate::Allocator;

type InnerHashTable<'alloc, T> = hashbrown::HashTable<T, &'alloc Allocator>;

/// A hash table without `Drop` that stores data in an arena allocator.
///
/// Just a thin wrapper around [`hashbrown::HashTable`], which disables the `Drop` implementation.
///
/// All APIs are the same, except create a [`HashTable`] with
/// either [`new_in`](HashTable::new_in) or [`with_capacity_in`](HashTable::with_capacity_in).
///
/// # Thread safety
///
/// This collection is neither `Send` nor `Sync`, even when its elements are.
///
/// ```compile_fail,E0277
/// use std::ops::Deref;
/// use swc_next_allocator::{Allocator, hash_table::HashTable};
///
/// let allocator = Allocator::new();
/// let collection = HashTable::<u32>::new_in(&allocator);
/// let shared = &collection;
/// std::thread::scope(|scope| {
///     scope.spawn(move || { shared.deref().allocator().alloc(1_u64); });
/// });
/// ```
///
/// # No `Drop`s
///
/// Static checks ensure `T` is not a [`Drop`] type.
pub struct HashTable<'alloc, T>(ManuallyDrop<InnerHashTable<'alloc, T>>);

impl<T: fmt::Debug> fmt::Debug for HashTable<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.iter()).finish()
    }
}

impl<'alloc, T> HashTable<'alloc, T> {
    /// Const assertion that `T` is not `Drop`.
    /// Must be referenced in all methods which create a `HashTable`.
    const ASSERT_T_IS_NOT_DROP: () = {
        assert!(
            !std::mem::needs_drop::<T>(),
            "Cannot create a HashTable<T> where T is a Drop type"
        );
    };

    /// Creates an empty [`HashTable`]. It will be allocated with the given allocator.
    ///
    /// The hash table is initially created with a capacity of 0, so it will not allocate
    /// until it is first inserted into.
    #[inline(always)]
    pub const fn new_in(allocator: &'alloc Allocator) -> Self {
        const { Self::ASSERT_T_IS_NOT_DROP };

        let inner = InnerHashTable::new_in(allocator);
        Self(ManuallyDrop::new(inner))
    }

    /// Creates an empty [`HashTable`] with the specified capacity.
    /// It will be allocated with the given allocator.
    ///
    /// The hash table will be able to hold at least `capacity` elements without reallocating.
    /// If `capacity` is 0, the hash table will not allocate.
    #[inline(always)]
    pub fn with_capacity_in(capacity: usize, allocator: &'alloc Allocator) -> Self {
        const { Self::ASSERT_T_IS_NOT_DROP };

        let inner = InnerHashTable::with_capacity_in(capacity, allocator);
        Self(ManuallyDrop::new(inner))
    }

    /// Calling this method produces a compile-time panic.
    ///
    /// This legacy guard shadows `hashbrown::HashTable::allocator`.
    /// Explicit `Deref` access remains available on the same thread.
    /// Thread safety is enforced by the collection's auto traits.
    #[allow(unfulfilled_lint_expectations)]
    #[expect(clippy::unused_self)]
    pub fn allocator(&self) -> &'alloc Allocator {
        const { panic!("This method cannot be called") };
        unreachable!();
    }
}

// Provide access to all `hashbrown::HashTable`'s methods via deref
impl<'alloc, T> Deref for HashTable<'alloc, T> {
    type Target = InnerHashTable<'alloc, T>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'alloc, T> DerefMut for HashTable<'alloc, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut InnerHashTable<'alloc, T> {
        &mut self.0
    }
}

impl<'alloc, T> IntoIterator for HashTable<'alloc, T> {
    type IntoIter = IntoIter<T, &'alloc Allocator>;
    type Item = T;

    #[inline(always)]
    fn into_iter(self) -> Self::IntoIter {
        let inner = ManuallyDrop::into_inner(self.0);
        inner.into_iter()
    }
}

impl<'alloc, 'i, T> IntoIterator for &'i HashTable<'alloc, T> {
    type IntoIter = <&'i InnerHashTable<'alloc, T> as IntoIterator>::IntoIter;
    type Item = &'i T;

    #[inline(always)]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'alloc, 'i, T> IntoIterator for &'i mut HashTable<'alloc, T> {
    type IntoIter = <&'i mut InnerHashTable<'alloc, T> as IntoIterator>::IntoIter;
    type Item = &'i mut T;

    #[inline(always)]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use std::{hash::BuildHasher, ops::Deref};

    use super::{Entry, FxBuildHasher, HashTable};
    use crate::Allocator;

    #[test]
    fn entry_and_shared_access() {
        const { assert!(!std::mem::needs_drop::<HashTable<'_, u32>>()) };

        let allocator = Allocator::new();
        let mut table = HashTable::<u32>::new_in(&allocator);
        let hash = FxBuildHasher.hash_one(1_u32);
        match table.entry(hash, |&v| v == 1, |&v| FxBuildHasher.hash_one(v)) {
            Entry::Vacant(entry) => {
                entry.insert(1);
            }
            Entry::Occupied(_) => panic!("unexpected occupied entry"),
        }

        let shared = &table;
        assert_eq!(shared.find(hash, |&v| v == 1), Some(&1));
        assert_eq!(shared.iter().next(), Some(&1));

        let cloned = shared.deref().clone();
        assert_eq!(cloned.find(hash, |&v| v == 1), Some(&1));
        assert_eq!(*shared.deref().allocator().alloc(3_u64), 3);
    }
}
