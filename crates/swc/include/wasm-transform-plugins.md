# Wasm transform plugins (v2 general-purpose full-AST ABI)

The native Node.js `@swc-next/core` and `@swc-next/transformer` bindings accept
ordered entries in `wasmPlugins`:

- `"/abs/path/to/plugin.wasm"`
- `["/abs/path/to/plugin.wasm", config]` (`config` may be a UTF-8 string or JSON-serializable object)
- `{ path: "/abs/path/to/plugin.wasm", config?, stage?: "afterParse" | "beforeCodegen" }`

Build a Wasm plugin (`wasm32-unknown-unknown` `cdylib`) with the
[`swc_next_plugin`](../../swc_plugin) Rust SDK:

```rust
use swc_next_plugin::{PluginContext, TransformPlugin};

pub struct MyPlugin;

impl TransformPlugin for MyPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String> {
        let _filename = ctx.filename();
        let _config = ctx.config();
        let _ast = ctx.ast(); // zero-copy read-only full AST view in guest memory
        // Call ctx.ast_mut() to mutate any JS/TS/JSX AST node.
        Ok(())
    }
}

swc_next_plugin::export_wasm_plugin!(MyPlugin);
```

## Runtime model

- Compiled modules and pre-linked `InstancePre` handles are cached in memory by
  absolute path (load failures are not cached).
- Each worker thread reuses one warm Wasmtime `Store` + `Instance` per module path
  (verifying ABI version, AST layout fingerprint, memory, and exports once on
  instantiation) and returns healthy instances to a per-module idle pool on thread
  exit. Any trap, fuel exhaustion, diagnostic error, or linear memory growth past
  the 16 MiB reuse threshold discards the instance so the next pass starts fresh.
- The host serializes the native-layout `ffi2` AST directly into guest linear memory
  without an intermediate host buffer; the guest reuses aligned I/O buffers across
  calls and performs zero-copy reads with copy-on-write mutation.
- Resource limits: 100M Wasmtime fuel per pass, 512 KiB Wasm stack, 128 MiB guest
  linear memory hard cap (16 MiB reuse threshold), 10,000 table elements, 16 MiB
  module size, and 32 MiB message size.
- Comments and source maps remain host-owned and are preserved across passes.

## ABI v2

Guest exports:

| Export | Wasm signature | Contract |
| --- | --- | --- |
| `memory` | `memory32` | Contiguous guest linear memory |
| `swc_next_plugin_abi` | `() -> i32` | Returns `2` |
| `swc_next_plugin_ast_fingerprint` | `() -> i64` | Returns `swc_next_ecma_ast::ffi2::AST_LAYOUT_FINGERPRINT` |
| `swc_next_plugin_alloc` | `(i32) -> i32` | Allocates an 8-byte aligned input buffer; `0` fails |
| `swc_next_plugin_transform` | `(i32, i32, i32, i32, i32) -> i64` | `(ptr, ast_len, filename_len, config_len, stage)` |

The host writes `[ast_bytes][filename_bytes][config_bytes]` at `ptr`, where
`ast_bytes` is the full native-layout `swc_next_ecma_ast::ffi2` AST buffer.

Return value packing (`u64`):
- `0`: AST unchanged (host skips deserialization and validation).
- Low 32 bits = output pointer, high 32 bits = length (bit 31 set marks a UTF-8
  diagnostic error message instead of a serialized AST buffer).
- When bit 31 is clear, the host validates the full AST buffer with
  `swc_next_ecma_ast::ffi2::deserialize` (full schema, bounds, tree structure,
  and UTF-8/WTF-8 checks) before copying into the host arena.
