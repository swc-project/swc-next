#[cfg(target_arch = "wasm32")]
mod ast;
#[cfg(target_arch = "wasm32")]
mod generated {
    mod ast_builder;
    mod ast_property;
    pub(super) mod ast_visitor;
}

#[cfg(target_arch = "wasm32")]
pub use ast::{Ast, run as run_wasm_plugin};
#[cfg(target_arch = "wasm32")]
use ast::{encode_span, pack, unpack};
#[cfg(target_arch = "wasm32")]
pub use generated::ast_visitor::{
    Traverse, TraverseMut, TraverseMutWith, TraverseWith, Visit, VisitMut, VisitMutWith, VisitWith,
};

/// Exports a Wasm AST transform taking `&Allocator` and `&mut AstCtx<'_>`.
///
/// The callback has signature `for<'a> fn(&'a Allocator, &mut AstCtx<'a>)`.
/// Use the supplied allocator to create ASTs and allocate temporary data.
///
/// Enable the `wasm_plugin` feature and build the plugin as a
/// `wasm32-unknown-unknown` cdylib. Build the matching provider separately
/// without this feature.
///
/// Pass `-C link-arg=--global-base=1114112` to leave room for the provider's
/// static data. If the plugin has no active data, also pass
/// `-C link-arg=--export=__heap_base`.
///
/// The final context, including any replacement, must have a valid `Program`
/// root and preserve the exact input source bytes. The host keeps the original
/// source and resolves returned spans and source-backed strings against it.
#[macro_export]
macro_rules! wasm_plugin {
    ($transform:path) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_ast_transform(
            reserved_input: u32,
            root: u32,
            flags: u32,
            result_descriptor: u32,
        ) -> u32 {
            // SAFETY: The host initialized the reserved tables and supplies
            // the result descriptor storage.
            unsafe {
                $crate::__private::run_wasm_plugin(
                    reserved_input,
                    root,
                    flags,
                    result_descriptor,
                    $transform,
                )
            }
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
