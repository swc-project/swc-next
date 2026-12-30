use std::{alloc::Layout, cell::Cell, ptr::NonNull};

mod allocator_api;
pub mod boxed;
pub mod hash_map;
pub mod hash_set;
pub mod hash_table;
#[cfg(feature = "track_allocations")]
#[doc(hidden)]
pub mod tracking;
pub mod vec;
pub mod wtf8;

#[cfg(all(target_arch = "wasm32", feature = "wasm_plugin"))]
mod wasm_plugin;

cfg_select! {
    all(target_arch = "wasm32", feature = "wasm_plugin") => {
        use wasm_plugin::Arena;
    }
    _ => {
        use bumpalo::Bump as Arena;
    }
}

pub use oxc_index::{Idx, IndexSlice, IndexVec, define_index_type, define_nonmax_u32_index_type};

pub trait CloneIn<'a>: Sized {
    type Cloned;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned;
}

macro_rules! impl_clone_in_trivial {
    ($i:ty) => {
        impl<'a> CloneIn<'a> for $i {
            type Cloned = $i;

            fn clone_in(&self, _allocator: &'a Allocator) -> Self::Cloned {
                self.clone()
            }
        }
    };
}

impl_clone_in_trivial!(bool);
impl_clone_in_trivial!(f64);

impl<'a> CloneIn<'a> for &[u8] {
    type Cloned = &'a [u8];

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned {
        #[cfg(feature = "track_allocations")]
        let _op = tracking::allocate();
        allocator.arena.alloc_slice_copy(self)
    }
}

impl<'a> CloneIn<'a> for &wtf8::Wtf8 {
    type Cloned = &'a wtf8::Wtf8;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned {
        let bytes = self.as_bytes().clone_in(allocator);
        // SAFETY: Copying valid WTF-8 bytes preserves their encoding.
        unsafe { wtf8::Wtf8::from_bytes_unchecked(bytes) }
    }
}

impl<'a, 'src, C: 'a, T> CloneIn<'a> for boxed::Box<'src, T>
where
    T: CloneIn<'a, Cloned = C>,
{
    type Cloned = boxed::Box<'a, C>;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned {
        allocator.boxed((**self).clone_in(allocator))
    }
}

impl<'a, 'src, C: 'a, T> CloneIn<'a> for vec::ArenaVec<'src, T>
where
    T: CloneIn<'a, Cloned = C>,
{
    type Cloned = vec::ArenaVec<'a, C>;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned {
        let mut cloned = vec::ArenaVec::with_capacity_in(self.len(), allocator);
        for item in self {
            cloned.push(item.clone_in(allocator));
        }
        cloned
    }
}

impl<'a, C, T> CloneIn<'a> for Option<T>
where
    T: CloneIn<'a, Cloned = C>,
{
    type Cloned = Option<C>;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned {
        self.as_ref().map(|it| it.clone_in(allocator))
    }
}

impl<'a, C, T> CloneIn<'a> for Cell<T>
where
    T: Copy + CloneIn<'a, Cloned = C>,
{
    type Cloned = Cell<C>;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned {
        Cell::new(self.get().clone_in(allocator))
    }
}

/// This trait works similarly to the standard library [`From`] trait.
pub trait FromIn<'a, T>: Sized {
    /// Converts to this type from the input type within the given `allocator`.
    fn from_in(value: T, allocator: &'a Allocator) -> Self;
}

/// This trait works similarly to the standard library [`Into`] trait.
pub trait IntoIn<'a, T>: Sized {
    /// Converts this type into the inferred target type within the given `allocator`.
    fn into_in(self, allocator: &'a Allocator) -> T;
}

impl<'a, T> FromIn<'a, T> for T {
    #[inline(always)]
    fn from_in(t: T, _: &'a Allocator) -> T {
        t
    }
}

impl<'a, T, U> IntoIn<'a, U> for T
where
    U: FromIn<'a, T>,
{
    #[inline]
    fn into_in(self, allocator: &'a Allocator) -> U {
        U::from_in(self, allocator)
    }
}

impl<'a> FromIn<'a, String> for &'a str {
    #[inline(always)]
    fn from_in(value: String, allocator: &'a Allocator) -> Self {
        allocator.alloc_str(value.as_str())
    }
}

impl<'a, T> FromIn<'a, T> for boxed::Box<'a, T> {
    #[inline(always)]
    fn from_in(value: T, allocator: &'a Allocator) -> Self {
        boxed::Box::new_in(value, allocator)
    }
}

impl<'a, T> FromIn<'a, Option<T>> for Option<boxed::Box<'a, T>> {
    #[inline(always)]
    fn from_in(value: Option<T>, allocator: &'a Allocator) -> Self {
        value.map(|it| boxed::Box::new_in(it, allocator))
    }
}

/// An arena allocator for use on one thread at a time.
///
/// Shared references cannot cross thread boundaries because allocation mutates
/// unsynchronized arena state.
/// Wasm plugins receive an allocator from their transform entry point.
///
/// ```compile_fail,E0277
/// use swc_next_allocator::Allocator;
///
/// let allocator = Allocator::new();
/// let shared = &allocator;
/// std::thread::scope(|scope| {
///     scope.spawn(move || { shared.alloc(1_u64); });
/// });
/// ```
#[cfg_attr(
    all(target_arch = "wasm32", feature = "wasm_plugin"),
    repr(transparent)
)]
pub struct Allocator {
    arena: Arena,
}

impl Allocator {
    #[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
    pub fn new() -> Self {
        Self {
            arena: Arena::new(),
        }
    }

    #[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
    pub fn reset(&mut self) {
        #[cfg(feature = "track_allocations")]
        let _op = tracking::release(self);
        self.arena.reset();
    }

    #[doc(hidden)]
    pub fn allocated_bytes(&self) -> usize {
        self.arena.allocated_bytes()
    }

    pub fn alloc<T>(&self, value: T) -> &mut T {
        #[cfg(feature = "track_allocations")]
        let _op = tracking::allocate();
        self.arena.alloc(value)
    }

    pub fn alloc_str(&self, s: &str) -> &str {
        #[cfg(feature = "track_allocations")]
        let _op = tracking::allocate();
        self.arena.alloc_str(s)
    }

    /// Allocates uninitialized storage with the requested layout.
    #[doc(hidden)]
    pub fn alloc_layout(&self, layout: Layout) -> NonNull<u8> {
        #[cfg(feature = "track_allocations")]
        let _op = tracking::allocate();
        self.arena.alloc_layout(layout)
    }

    /// `multi_index_vec!` expands in other crates. Keep the feature check here.
    #[doc(hidden)]
    #[inline(always)]
    pub fn alloc_buffer(&self, layout: Layout, _old_capacity: u32) -> NonNull<u8> {
        #[cfg(feature = "track_allocations")]
        if _old_capacity != 0 {
            let _op = tracking::resize();
            return self.arena.alloc_layout(layout);
        }
        self.alloc_layout(layout)
    }

    /// Tries to allocate uninitialized storage with the requested layout.
    ///
    /// The storage remains valid until the allocator is reset or dropped.
    ///
    /// # Errors
    ///
    /// Returns an error if the arena cannot satisfy the allocation.
    #[inline(always)]
    pub fn try_alloc_layout(&self, layout: Layout) -> Result<NonNull<u8>, bumpalo::AllocErr> {
        #[cfg(feature = "track_allocations")]
        let _op = tracking::allocate();
        self.arena.try_alloc_layout(layout)
    }

    pub fn boxed<T>(&self, value: T) -> boxed::Box<'_, T> {
        boxed::Box::new_in(value, self)
    }

    pub fn vec<T>(&self) -> vec::ArenaVec<'_, T> {
        vec::ArenaVec::new_in(self)
    }
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
impl Default for Allocator {
    fn default() -> Self {
        Self::new()
    }
}
