# swc_formatter_host

Formatting sessions for SWC Next document producers. Provides shared layout options, document decoding, and embedded-language dispatch.

**Experimental and unstable.** APIs and document formats may change.

Use `FormatSession` with a language-specific producer or an encoded document. Language formatters provide parsing and syntax options; applications provide embedded-language dispatch. See the [crate API](src/lib.rs) for session usage and document lifetimes.

For producers that implement `RangeDocumentProducer`, call `FormatSession::produce_range` with one UTF-8 byte range. The returned `RangeDocument` carries the actual source range and layout. Call `print` for the replacement text or `into_document` to pass that layout to another printer.

An `EmbeddedDispatcher` can implement either or both methods.

| Parent calls | Dispatcher implements | Request | Return type |
| --- | --- | --- | --- |
| `embed_text` | `dispatch_text` | `TextRequest` with a source string | `DispatchResult<Doc>` |
| `embed_template` | `dispatch_template` | `TemplateRequest` with literal segments between expressions | `DispatchResult<TemplateDocument>` |

Both calls inherit the session’s layout, allocator, and nesting limit.
`DispatchOutcome::Fallback` asks the parent to use its ordinary layout for that site.
Construct each template slot with `Writer::interpolation_slot` and add it to the Doc with `Writer::write_fragment`.

## Wasm plugins

The default `wasm` feature enables `wasm::WasmPlugin` with Wasmtime on native
targets. Reuse the plugin across files to compile and link the module once.
Each request gets a fresh instance.
Pass a local module's bytes to `WasmPlugin::new`, then pass the plugin, source
and file path to `FormatSession::produce`. The same dispatcher can route nested
documents to native producers and both kinds of Wasm plugin.

| Plugin | Result used by the Rust host |
| --- | --- |
| SWC v1 | A decoded SWCD document whose groups the host can lay out |
| dprint schema 4 | Preformatted UTF-8 text wrapped with `Writer::literal_text` |

Use `WasmPlugin::info` to discover the plugin name and file associations.
The [command-line example](../swc_formatter#wasm-plugins) combines both protocols.
Use the [Rust SDK](../swc_formatter_plugin) to build a document producer.
Use trusted whole-document plugins. See the [ABI and limits](src/wasm.rs).

## Testing

Unit tests cover formatting sessions, embedded-language dispatch, and error handling.

```sh
cargo test -p swc_next_formatter_host --locked
cargo test -p swc_next_formatter_host --no-default-features --locked
```
