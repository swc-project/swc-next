mod abi;
mod ast;
mod generated {
    mod ast_builder;
    mod ast_property;
}

pub use abi::get;
use abi::{encode_span, pack, unpack};
pub use ast::{Ast, DiagnosticCollector, Metadata, run as run_wasm_plugin};

/// Exports a Wasm AST transform taking `&Allocator`, `&Metadata`, `&mut AstCtx<'_>`, and
/// `&mut DiagnosticCollector`.
///
/// The callback has signature
/// `for<'a> fn(&'a Allocator, &Metadata, &mut AstCtx<'a>, &mut DiagnosticCollector)`.
/// Use the supplied allocator to create ASTs and allocate temporary data.
///
/// Enable the `wasm_plugin` feature on `swc_next_ecma_ast` and build the plugin as
/// a position-independent side module. From a crate under `plugins/wasm`, with
/// nightly and `rust-src` installed, run `cargo +nightly build-wasm-plugin`.
/// The alias rebuilds the target standard library as PIC and links the guest cdylib.
///
/// In another workspace, copy `plugins/wasm/.cargo/config.toml` to `.cargo/config.toml`
/// and define a `wasm-release` profile with `inherits = "release"` and `lto = "fat"`.
/// Keep the side-module linker flags out of host and AST provider builds.
///
/// The final context, including any replacement, must have a valid `Program`
/// root and preserve the exact input source bytes. The host keeps the original
/// source and resolves returned spans and source-backed strings against it.
///
/// Wasm plugins cannot take the address of an imported provider function. The
/// linker emits a `GOT.func` import for such references, which the SWC Next
/// plugin relinker rejects. Keep provider function references as direct calls.
#[macro_export]
macro_rules! wasm_plugin {
    ($transform:path) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_guest_transform(input: u32) {
            // SAFETY: The linker passes the live provider input handle.
            unsafe { $crate::__private::run_wasm_plugin(input, $transform) }
        }
    };
}
