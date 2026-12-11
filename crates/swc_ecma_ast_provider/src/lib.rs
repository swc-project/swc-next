//! WebAssembly exports for the SWC Next plugin AST.
//!
//! Build with `cargo build -p swc_next_ecma_ast_provider --target wasm32-unknown-unknown --profile wasm-release`.

#[cfg(target_arch = "wasm32")]
use swc_next_ecma_ast::SubRange;

#[cfg(target_endian = "little")]
#[doc(hidden)]
pub mod abi;
#[cfg(target_arch = "wasm32")]
mod allocator;
#[cfg(target_arch = "wasm32")]
mod generated {
    pub(super) mod wasm_walk;
}
#[cfg(target_arch = "wasm32")]
mod provider;
#[cfg(target_arch = "wasm32")]
mod transfer_input;
#[cfg(target_arch = "wasm32")]
mod wire;
