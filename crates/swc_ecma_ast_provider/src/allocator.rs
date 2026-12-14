use std::{
    alloc::{GlobalAlloc, Layout},
    ptr::{self, NonNull},
};

use swc_next_allocator::Allocator;

#[link(wasm_import_module = "swc_ast_allocator")]
unsafe extern "C" {
    fn alloc(size: usize, align: usize) -> *mut u8;
    fn dealloc(ptr: *mut u8, size: usize, align: usize);
    fn realloc(ptr: *mut u8, size: usize, align: usize, new_size: usize) -> *mut u8;
}

struct GuestAllocator;

// SAFETY: The guest forwards these functions to its global allocator. Both
// modules use the same linear memory.
unsafe impl GlobalAlloc for GuestAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { alloc(layout.size(), layout.align()) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { dealloc(ptr, layout.size(), layout.align()) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        unsafe { realloc(ptr, layout.size(), layout.align(), new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: GuestAllocator = GuestAllocator;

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
