use std::{
    alloc::{GlobalAlloc, Layout, handle_alloc_error},
    cell::UnsafeCell,
    marker::PhantomData,
    ptr::{self, NonNull},
    slice, str,
};

use allocator_api2::alloc::{AllocError, Allocator as AllocatorApi};
use bumpalo::AllocErr;

#[link(wasm_import_module = "swc_ast")]
unsafe extern "C" {
    fn swc_provider_heap_alloc(size: usize, align: usize) -> *mut u8;
    fn swc_provider_heap_dealloc(ptr: *mut u8, size: usize, align: usize);
    fn swc_provider_heap_realloc(
        ptr: *mut u8,
        size: usize,
        align: usize,
        new_size: usize,
    ) -> *mut u8;
    fn swc_provider_arena_alloc(handle: u32, size: usize, align: usize) -> *mut u8;
    fn swc_provider_arena_allocated_bytes(handle: u32) -> usize;
}

struct ProviderHeap;

// SAFETY: The provider uses the same linear memory and implements Rust's
// allocation contract for all relinked instances in a worker.
unsafe impl GlobalAlloc for ProviderHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { swc_provider_heap_alloc(layout.size(), layout.align()) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { swc_provider_heap_dealloc(ptr, layout.size(), layout.align()) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        unsafe { swc_provider_heap_realloc(ptr, layout.size(), layout.align(), new_size) }
    }
}

#[global_allocator]
static HEAP: ProviderHeap = ProviderHeap;

/// A reference to the provider's arena in shared linear memory.
#[repr(transparent)]
pub(super) struct Arena {
    handle: u32,
    _not_sync: PhantomData<UnsafeCell<()>>,
}

impl Arena {
    pub(super) fn allocated_bytes(&self) -> usize {
        unsafe { swc_provider_arena_allocated_bytes(self.handle) }
    }

    #[allow(clippy::mut_from_ref)]
    pub(super) fn alloc<T>(&self, value: T) -> &mut T {
        let ptr = self.alloc_layout(Layout::new::<T>()).cast::<T>().as_ptr();
        // SAFETY: The arena returns fresh, aligned storage for this allocation.
        unsafe {
            ptr.write(value);
            &mut *ptr
        }
    }

    pub(super) fn alloc_slice_copy<T: Copy>(&self, values: &[T]) -> &[T] {
        let layout = Layout::array::<T>(values.len()).unwrap();
        let ptr = self.alloc_layout(layout).cast::<T>().as_ptr();
        // SAFETY: The new allocation can hold all elements of the source.
        unsafe {
            ptr.copy_from_nonoverlapping(values.as_ptr(), values.len());
            slice::from_raw_parts(ptr, values.len())
        }
    }

    pub(super) fn alloc_str(&self, value: &str) -> &str {
        // SAFETY: Copying the bytes preserves their UTF-8 encoding.
        unsafe { str::from_utf8_unchecked(self.alloc_slice_copy(value.as_bytes())) }
    }

    pub(super) fn try_alloc_layout(&self, layout: Layout) -> Result<NonNull<u8>, AllocErr> {
        if layout.size() == 0 {
            // A zero-sized allocation needs an aligned non-null pointer.
            return Ok(unsafe {
                NonNull::new_unchecked(ptr::without_provenance_mut(layout.align()))
            });
        }
        NonNull::new(unsafe {
            swc_provider_arena_alloc(self.handle, layout.size(), layout.align())
        })
        .ok_or(AllocErr)
    }

    pub(super) fn alloc_layout(&self, layout: Layout) -> NonNull<u8> {
        self.try_alloc_layout(layout)
            .unwrap_or_else(|_| handle_alloc_error(layout))
    }
}

// SAFETY: The provider's bump arena yields disjoint allocations and frees them
// together. A shared borrow keeps the arena alive and prevents a reset.
unsafe impl AllocatorApi for &Arena {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        let ptr = self.try_alloc_layout(layout).map_err(|_| AllocError)?;
        Ok(NonNull::slice_from_raw_parts(ptr, layout.size()))
    }

    unsafe fn deallocate(&self, _ptr: NonNull<u8>, _layout: Layout) {}
}

impl crate::Allocator {
    /// Returns the borrowed arena handle used to create a provider AST.
    #[doc(hidden)]
    pub fn provider_handle(&self) -> u32 {
        self.arena.handle
    }

    /// Reconstructs a borrowed arena reference from its provider handle.
    ///
    /// # Safety
    ///
    /// `handle` must refer to a live provider arena for the returned
    /// allocator's lifetime.
    #[doc(hidden)]
    pub unsafe fn from_provider_handle(handle: u32) -> Self {
        Self {
            arena: Arena {
                handle,
                _not_sync: PhantomData,
            },
        }
    }
}
