//! WebAssembly exports for the SWC Next plugin AST.
//!
//! Build with `cargo build -p swc_next_ecma_ast_provider --target wasm32-unknown-unknown --profile wasm-release`.

#![cfg(target_arch = "wasm32")]

use swc_next_ecma_ast::SubRange;

mod allocator;
mod generated {
    pub(super) mod wasm_walk;
}
mod provider;
mod wire;
