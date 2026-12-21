mod abi;
mod ast;
mod generated {
    mod ast_builder;
    mod ast_property;
}

pub use abi::get;
use abi::{encode_span, pack, unpack};
pub use ast::{Ast, run as run_wasm_plugin};

/// Exports a Wasm AST transform taking `&Allocator` and `&mut AstCtx<'_>`.
///
/// The callback has signature `for<'a> fn(&'a Allocator, &mut AstCtx<'a>)`.
/// Use the supplied allocator to create ASTs and allocate temporary data.
///
/// Enable the `wasm_plugin` feature on `swc_next_ecma_ast` and build the plugin as
/// a position-independent side module. From the plugin crate, with nightly and
/// `rust-src` installed, rebuild the target standard library as PIC:
///
/// ```sh
/// cargo +nightly rustc -Zbuild-std=std,panic_abort --locked --lib --crate-type cdylib \
///   --target wasm32-unknown-unknown --config 'target.wasm32-unknown-unknown.rustflags=["-Crelocation-model=pic"]' \
///   --profile wasm-release -- -Clink-arg=--shared \
///   -Clink-arg=-Bsymbolic -Clink-arg=--export-if-defined=__wasm_call_ctors
/// ```
///
/// `wasm-release` is this workspace's fat-LTO profile. In another workspace,
/// use `--release` with `lto = "fat"` in `[profile.release]`. The linker flags apply
/// only to the final guest cdylib. Export the optional constructor entry so the
/// linked module can call it once on startup, after data relocations.
///
/// The final context, including any replacement, must have a valid `Program`
/// root and preserve the exact input source bytes. The host keeps the original
/// source and resolves returned spans and source-backed strings against it.
///
/// PIC guests cannot take the address of an imported provider function. The
/// linker emits a `GOT.func` import for such references, which the SWC Next
/// plugin relinker rejects. Keep provider function references as direct calls.
#[macro_export]
macro_rules! wasm_plugin {
    ($transform:path) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn swc_guest_transform(
            ast: u32,
            arena: $crate::__private::Allocator,
        ) -> u32 {
            // SAFETY: The linker passes the live AST and its borrowed arena.
            unsafe { $crate::__private::run_wasm_plugin(ast, arena, $transform) }
        }
    };
}
