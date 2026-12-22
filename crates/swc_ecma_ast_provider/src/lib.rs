//! WebAssembly exports for the SWC Next plugin AST.
//!
//! Regenerate the bundled Wasm main module with `cargo run --locked -p ast_tools`.
//!
//! # ABI Overview
//!
//! Three parties interact across this boundary:
//! - **Host** (`swc_next::js::wasm_plugin`): Wasmtime runtime that transfers AST tables
//!   in/out of linear memory and invokes the plugin chain.
//! - **Provider** (this crate, compiled to `provider.wasm`): owns the shared heap,
//!   per-transform arena, and live `OwnedAst` tables.
//! - **Guest** (a PIC plugin using `swc_next_ecma_ast/wasm_plugin`): imports AST
//!   operations from module `"swc_ast"` and exports `swc_guest_transform`. The
//!   host relinks the provider and all guests in an instance into one module.
//!
//! Export prefixes indicate who exports each function and which subsystem it belongs to:
//! - `swc_guest_*`: **Guest -> Host** plugin entrypoint (`swc_guest_transform`).
//! - `swc_provider_host_*`: **Provider -> Host** lifecycle and table transfer protocol.
//! - `swc_provider_heap_*`: **Provider** shared global Rust heap (`GlobalAlloc`).
//! - `swc_provider_arena_*`: **Provider -> Guest** per-transform bump arena (`&Allocator`).
//! - `swc_provider_ast_*`: **Provider -> Guest** AST context, table, node, extra-data,
//!   string, comment, and generated node-accessor operations.
//!
//! Two `u32` values returned together are packed into one `u64` with the first value in
//! the low 32 bits and the second in the high 32 bits (`low as u64 | (high as u64) << 32`),
//! used for `(ptr, len)` byte slices, `(start, end)` spans, and `(ast, arena)` handles.
//!
//! # Per-Transform Call Flow
//!
//! ```text
//! Host (once per worker)
//!   1. swc_provider_host_abi_version()        -> verify ABI_VERSION
//!   2. swc_provider_host_alloc_descriptor()   -> allocate reusable section descriptor
//!
//! Host (per AST)
//!   3. swc_provider_host_prepare_input(...)   -> allocate reserved input + tables,
//!                                                 write table ranges
//!   4. memory[range].copy_from_slice(...)     -> copy host AST tables into linear memory
//!   5. swc_provider_host_commit_input(...)    -> finalize OwnedAst, return (ast0, arena)
//!   6. Guest::swc_guest_transform(ast, arena)    (repeated for each plugin in chain)
//!        └─ Guest calls swc_provider_ast_* / swc_provider_arena_* on the shared OwnedAst
//!   7. swc_provider_host_describe_output(...) -> write output section ranges to desc
//!   8. Sections::apply(host_ast)              -> copy transformed tables back to host
//!   9. swc_provider_ast_ctx_drop(ast)         -> release the guest AST
//! ```

#[cfg(target_endian = "little")]
#[doc(hidden)]
pub mod abi;
#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
mod allocator;
#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
mod provider;
#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
mod transfer_input;
