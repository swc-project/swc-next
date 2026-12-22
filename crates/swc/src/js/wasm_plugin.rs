//! Wasm plugin runtime for SWC Next AST plugins.
//!
//! Runtime-independent plugin relinking and ABI orchestration live in
//! `swc_next_plugin_runtime`. The Wasmtime implementation is provided by
//! `wasm_next_plugin_runtime_wasmtime`.

pub use swc_next_plugin_runtime::{Memory, Runtime, Value, WasmPlugin};
pub use wasm_next_plugin_runtime_wasmtime::{
    AstHandle, WasmPluginInstance, WasmPluginRuntime, WasmtimeMemory, WasmtimeRuntime,
};
