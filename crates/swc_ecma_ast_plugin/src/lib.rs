//! AST API for SWC Next plugins. On Wasm, AST operations use the matching SWC
//! AST provider and its shared linear memory. Native builds use the native AST
//! API, which allows running a transform directly in Rust tests.
//! Enum discriminants used across the Wasm boundary are part of the plugin ABI.
//!
//! Compile the plugin as a `cdylib` for `wasm32-unknown-unknown` and export a
//! function taking `&mut AstCtx<'_>` with [`wasm_plugin!`].
//! Pass `-C link-arg=--global-base=1114112` to rustc when linking the plugin.
//! This leaves room above the shared stack for the AST provider's static data.
//! A plugin without active data must also pass `-C link-arg=--export=__heap_base`
//! so the host can locate the start of its heap.

#[cfg(target_arch = "wasm32")]
mod wasm;
#[cfg(target_arch = "wasm32")]
pub use wasm::{Ast, run};
#[cfg(target_arch = "wasm32")]
include!("wasm_modules.rs");
#[cfg(not(target_arch = "wasm32"))]
pub use swc_next_ecma_ast::*;

#[macro_export]
macro_rules! wasm_plugin {
    ($transform:path) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        extern "C" fn swc_ast_transform(ast: u32) {
            // SAFETY: The host passes the live handle of the current AST.
            unsafe { $crate::run(ast, $transform) };
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_ast_guest_alloc(size: usize, align: usize) -> *mut u8 {
            let layout = ::std::alloc::Layout::from_size_align(size, align).unwrap();
            unsafe { ::std::alloc::alloc(layout) }
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_ast_guest_dealloc(ptr: *mut u8, size: usize, align: usize) {
            let layout = ::std::alloc::Layout::from_size_align(size, align).unwrap();
            unsafe { ::std::alloc::dealloc(ptr, layout) };
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_ast_guest_realloc(
            ptr: *mut u8,
            size: usize,
            align: usize,
            new_size: usize,
        ) -> *mut u8 {
            let layout = ::std::alloc::Layout::from_size_align(size, align).unwrap();
            unsafe { ::std::alloc::realloc(ptr, layout, new_size) }
        }
    };
}
