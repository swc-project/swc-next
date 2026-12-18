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
        unsafe { swc_ast_alloc(layout.size(), layout.align()) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { swc_ast_dealloc(ptr, layout.size(), layout.align()) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        unsafe { swc_ast_realloc(ptr, layout.size(), layout.align(), new_size) }
    }
}

#[global_allocator]
static HEAP: ProviderHeap = ProviderHeap;

#[inline(never)]
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_ast_alloc(size: usize, align: usize) -> *mut u8 {
    unsafe { System.alloc(Layout::from_size_align(size, align).unwrap()) }
}

#[inline(never)]
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_ast_dealloc(ptr: *mut u8, size: usize, align: usize) {
    unsafe { System.dealloc(ptr, Layout::from_size_align(size, align).unwrap()) }
}

#[inline(never)]
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_ast_realloc(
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

/// `handle` must denote a live arena and the caller must pass a valid layout.
#[unsafe(no_mangle)]
unsafe extern "C" fn ast_allocator_alloc(handle: u32, size: usize, align: usize) -> *mut u8 {
    let allocator = unsafe { &*ptr::with_exposed_provenance::<Allocator>(handle as usize) };
    let layout = Layout::from_size_align(size, align).unwrap();
    allocator
        .try_alloc_layout(layout)
        .map_or(ptr::null_mut(), NonNull::as_ptr)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_allocator_allocated_bytes(handle: u32) -> usize {
    let allocator = unsafe { &*ptr::with_exposed_provenance::<Allocator>(handle as usize) };
    allocator.allocated_bytes()
}
