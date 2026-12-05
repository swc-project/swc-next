# swc_formatter_host

Formatting sessions for SWC Next document producers. Provides shared layout options, document decoding, and embedded-language dispatch.

**Experimental and unstable.** APIs and document formats may change.

Use `FormatSession` with a language-specific producer or an encoded document. Language formatters provide parsing and syntax options; applications provide embedded-language dispatch. See the [crate API](src/lib.rs) for session usage and document lifetimes.

For producers that implement `RangeDocumentProducer`, call `FormatSession::produce_range` with one UTF-8 byte range. The returned `RangeDocument` carries the actual source range and layout. Call `print` for the replacement text or `into_document` to pass that layout to another printer.

Implement `EmbeddedDispatcher::dispatch` for a plain embedded document such as
a Markdown code fence. Implement `dispatch_template` for a template with
literal segments and interpolation slots. Both calls inherit the session’s
layout, allocator, and nesting limit.

## Testing

Unit tests cover formatting sessions, embedded-language dispatch, and error handling.

```sh
cargo test -p swc_next_formatter_host --locked
```
