//! WebAssembly exports for the SWC Next plugin AST.
//!
//! Regenerate the bundled Wasm main module with `cargo run --locked -p ast_tools`.
//!
//! # ABI Overview
//!
//! Three parties interact across this boundary:
//! - **Host** (`swc_next_plugin_backend_wasmtime`): Wasmtime runtime that transfers AST tables
//!   in/out of linear memory and invokes the plugin chain.
//! - **Provider** (this crate, compiled to `provider.wasm`): owns the shared heap,
//!   per-transform arena, and live `Input` tables.
//! - **Guest** (a PIC plugin using `swc_next_ecma_ast/wasm_plugin`): imports AST
//!   operations from module `"swc_ast"` and exports `swc_guest_transform`. The
//!   host relinks the provider and all guests in an instance into one module.
//!
//! Export prefixes indicate who exports each function and which subsystem it belongs to:
//! - `swc_guest_*`: **Guest -> Host** plugin entrypoint (`swc_guest_transform`).
//! - `swc_provider_host_*`: **Provider -> Host** lifecycle and input preparation protocol.
//! - `swc_provider_heap_*`: **Provider** shared global Rust heap (`GlobalAlloc`).
//! - `swc_provider_arena_*`: **Provider -> Guest** per-transform bump arena (`&Allocator`).
//! - `swc_provider_ast_*`: **Provider -> Guest** AST context, table, node, extra-data,
//!   string, comment, and generated node-accessor operations.
//! - `swc_provider_metadata_*`: **Provider -> Guest** input metadata access.
//! - `swc_provider_diagnostic_*`: **Provider -> Guest** diagnostic collection.
//! - `swc_provider_input_*`: **Provider -> Guest/Host** input enter, sync, and drop.
//!
//! Two `u32` values returned together are packed into one `u64` with the first value in
//! the low 32 bits and the second in the high 32 bits (`low as u64 | (high as u64) << 32`),
//! used for `(ptr, len)` byte slices, `(start, end)` spans, and `(ast, arena)` handles.
//!
//! # Per-Transform Call Flow
//!
//! ```text
//! Host (once per worker)
//!   1. swc_provider_host_abi_version()            -> verify ABI_VERSION
//!
//! Host (per AST)
//!   2. swc_provider_host_input_alloc()            -> allocate Input, return address
//!   3. swc_provider_host_prepare_input_ast(...)   -> allocate AST tables, publish addr/cap
//!   4. memory[header.ast].copy_from_slice(...)    -> copy host AST tables and source
//!   5. swc_provider_host_prepare_input_metadata(...) -> allocate filename/diagnostics
//!   6. memory[header.metadata].copy_from_slice(...) -> copy filename
//!   7. swc_provider_input_commit(input)            -> commit host-written AST
//!   8. Guest::swc_guest_transform(input)           (repeated for each plugin in chain)
//!        └─ Guest calls swc_provider_input_split(input) to obtain the AST handle
//!           and arena handle, then builds AstCtx / Metadata / DiagnosticCollector.
//!   9. swc_provider_input_sync(input)              -> refresh header AST and diagnostics
//!  10. memory[header.ast / header.metadata.diagnostics] -> read transformed AST and diagnostics
//!  11. swc_provider_host_input_drop(input)         -> release Input and all allocations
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
