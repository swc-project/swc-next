use std::{
    alloc::{GlobalAlloc, Layout, System},
    ptr::{self, NonNull},
};

use swc_next_allocator::Allocator;

// Provider AST functions are also linked into secondary modules. Keep all
// Rust heap operations behind the same three non-inlined owner entry points.
struct ProviderHeap;

// SAFETY: These entry points delegate to System with the original layout.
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

/// Allocates memory from the worker's shared global Rust heap (`GlobalAlloc`).
///
/// Unlike [`swc_provider_arena_alloc`], allocations here are long-lived and freed
/// individually via [`swc_provider_heap_dealloc`]. Both the provider, secondary relinked
/// guest modules, and the host (when allocating static data for secondary
/// modules) share this heap so all modules use one allocator.
#[inline(never)]
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_heap_alloc(size: usize, align: usize) -> *mut u8 {
    unsafe { System.alloc(Layout::from_size_align(size, align).unwrap()) }
}

/// Frees memory previously allocated with [`swc_provider_heap_alloc`] or
/// [`swc_provider_heap_realloc`].
#[inline(never)]
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_heap_dealloc(ptr: *mut u8, size: usize, align: usize) {
    unsafe { System.dealloc(ptr, Layout::from_size_align(size, align).unwrap()) }
}

/// Reallocates memory from the worker's shared global heap ([`swc_provider_heap_alloc`]).
#[inline(never)]
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_heap_realloc(
    ptr: *mut u8,
    size: usize,
    align: usize,
    new_size: usize,
) -> *mut u8 {
    unsafe { System.realloc(ptr, Layout::from_size_align(size, align).unwrap(), new_size) }
}

/// Owns the arena used by the input AST and ASTs built in the transform.
pub(super) struct AstArena(NonNull<Allocator>);

impl AstArena {
    pub(super) fn new() -> Self {
        Self(NonNull::from(Box::leak(Box::new(Allocator::new()))))
    }

    /// The caller keeps the arena alive until all its borrows are dropped.
    pub(super) unsafe fn borrow(&self) -> &'static Allocator {
        unsafe { self.0.as_ref() }
    }

    pub(super) fn reset(&mut self) {
        // SAFETY: The previous transform has ended and its AST is dropped.
        unsafe { self.0.as_mut().reset() };
    }
}

impl Drop for AstArena {
    fn drop(&mut self) {
        // SAFETY: This is the unique owner of the boxed allocator.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

/// Allocates from the per-transform bump arena (`&Allocator`) passed to a guest
/// via `swc_guest_transform`.
///
/// Unlike [`swc_provider_heap_alloc`], individual allocations are never freed; the entire
/// arena is reset in bulk by the next `swc_provider_host_prepare_input` call.
///
/// # Safety
///
/// `handle` must denote a live arena and `(size, align)` must form a valid [`Layout`].
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_arena_alloc(
    handle: u32,
    size: usize,
    align: usize,
) -> *mut u8 {
    let allocator = unsafe { &*ptr::with_exposed_provenance::<Allocator>(handle as usize) };
    let layout = Layout::from_size_align(size, align).unwrap();
    allocator
        .try_alloc_layout(layout)
        .map_or(ptr::null_mut(), NonNull::as_ptr)
}

/// Returns the total number of bytes currently allocated in the transform arena `handle`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_arena_allocated_bytes(handle: u32) -> usize {
    let allocator = unsafe { &*ptr::with_exposed_provenance::<Allocator>(handle as usize) };
    allocator.allocated_bytes()
}
