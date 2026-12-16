//! WebAssembly exports for the SWC Next plugin AST.
//!
//! Regenerate the bundled Wasm main module with `cargo run --locked -p ast_tools`.

#[cfg(target_endian = "little")]
#[doc(hidden)]
pub mod abi;
#[cfg(target_arch = "wasm32")]
mod allocator;
#[cfg(target_arch = "wasm32")]
mod provider;
#[cfg(target_arch = "wasm32")]
mod transfer_input;
