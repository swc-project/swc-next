# swc_formatter_json

Build layout documents from JSON and JSONC source for SWC Next formatting sessions.

Use the [JSON formatting API](../swc_formatter/README.md) for a complete
file or a selection. In a custom host, pass a `JsonDocumentProducer` to
`FormatSession::produce` or `FormatSession::produce_range`.

Run `cargo test -p swc_next_formatter --test api json` to test JSON formatting.
