# swc_formatter_plugin

Rust SDK for building SWC Next Wasm formatter plugins. A plugin produces a
layout document. The caller can combine it with other documents and print
it at the surrounding width.

**Experimental and unstable.** Use matching SDK and host versions.

Use a Rust library with `crate-type = ["cdylib"]`. Implement `FormatterPlugin`
and call `export_plugin!(MyPlugin)` once. See the [complete example](src/lib.rs)
and the [host protocol](../swc_formatter_host/src/wasm.rs).

```sh
cargo build --release --target wasm32-unknown-unknown
```

The SDK targets whole UTF-8 documents. Plugins can ask the host to format
embedded documents. Range formatting and structured templates are unavailable.

## Testing

```sh
cargo test -p swc_next_formatter_plugin --locked
```
