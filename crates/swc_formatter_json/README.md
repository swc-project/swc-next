# swc_formatter_json

Build layout documents from JSON and JSONC source for SWC Next formatting sessions.

Use [`swc_next_formatter::json::format`](../swc_formatter/README.md) to
format a complete file. In a custom host, pass a `JsonDocumentProducer` to
`FormatSession::produce`. See the [crate API](src/lib.rs) for syntax options.

Run `cargo test -p swc_next_formatter --test api json` to test JSON formatting.
