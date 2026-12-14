//! AST API for SWC Next plugins enabled by the `wasm_plugin` feature.
//! On Wasm, AST operations use the matching SWC AST provider and its shared
//! linear memory. The crate root exposes the selected AST backend.
//! Enum discriminants used across the Wasm boundary are part of the plugin ABI.
//! Build the provider without this feature in a separate Cargo invocation.
//!
//! Compile the plugin as a `cdylib` for `wasm32-unknown-unknown` and export a
//! function taking `&mut AstCtx<'_>` with [`wasm_plugin!`].
//! The entry point returns the current AST, including any replacement of the context.
//! Pass `-C link-arg=--global-base=1114112` to rustc when linking the plugin.
//! This leaves room above the shared stack for the AST provider's static data.
//! A plugin without active data must also pass `-C link-arg=--export=__heap_base`
//! so the host can locate the start of its heap.

#[cfg(target_arch = "wasm32")]
mod backend;
#[cfg(target_arch = "wasm32")]
mod wire;

#[cfg(target_arch = "wasm32")]
pub use backend::{Ast, run as run_wasm_plugin};

#[macro_export]
macro_rules! wasm_plugin {
    ($transform:path) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_ast_transform(ast: u32) -> u32 {
            // SAFETY: The host passes the live handle of the current AST.
            unsafe { $crate::__private::run_wasm_plugin(ast, $transform) }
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
