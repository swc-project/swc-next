# Native transform plugins (v2 zero-copy in-place AST ABI)

Build a native shared library (`cdylib`) with the [`swc_next_plugin`](../../swc_plugin)
Rust SDK using the same `rustc` version and `swc_next_ecma_ast` version as the host.

```rust
use swc_next_plugin::{PluginContext, TransformPlugin};

pub struct MyPlugin;

impl TransformPlugin for MyPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String> {
        let _filename = ctx.filename();
        let _config = ctx.config();
        let ast = ctx.ast_mut(); // direct in-place &mut Ast in host memory (zero copy)
        // Mutate any JS/TS/JSX AST node directly.
        Ok(())
    }
}

swc_next_plugin::export_native_plugin!(MyPlugin);
```

In Node.js (`@swc-next/core` or `@swc-next/transformer`), pass entries in `nativePlugins`:

```js
transformSync(source, {
  filename: "input.tsx",
  nativePlugins: [
    "/abs/path/to/plugin.dylib",
    ["/abs/path/to/plugin.dylib", { displayName: true }],
    { path: "/abs/path/to/plugin.dylib", config: { mode: "prod" }, stage: "beforeCodegen" },
  ],
});
```

- `export_native_plugin!` exports `swc_next_plugin_init_v2`, checks `abi_version`,
  `native_abi_fingerprint` (`rustc -vV` + AST schema/layout sizes), and `size`,
  and installs a host-forwarding `#[global_allocator]` so arena growth during
  in-place AST edits always uses the host's allocator safely.
- Both reads (`ctx.ast()`) and writes (`ctx.ast_mut()`) operate directly on the
  host's `AstCtx` with zero serialization and zero AST copying. Source maps and
  attached comments remain intact.
- Libraries run in-process without sandboxing, are cached by absolute path once
  loaded successfully, and are never unloaded. Only load trusted libraries.
