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

Both calls inherit the output line ending, allocator, and nesting limit. The host chooses widths and indentation when printing the document.
`DispatchOutcome::Fallback` asks the parent to use its ordinary layout for that site.
Construct each template slot with `Writer::interpolation_slot` and add it to the Doc with `Writer::write_fragment`.

## Testing

Unit tests cover formatting sessions, embedded-language dispatch, and error handling.

```sh
cargo test -p swc_next_formatter_host --locked
```
