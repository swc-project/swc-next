use std::alloc::{GlobalAlloc, Layout};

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
