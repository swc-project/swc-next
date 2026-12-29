# swc_json_parser

Parse JSON or JSONC as a stream of events with UTF-8 byte spans. Read keys,
numbers, strings and comments directly from the input without building a tree.
Whitespace and a leading BOM are skipped. A document can contain up to
`u32::MAX` bytes.

```rust
use swc_next_json_parser::{EventKind, ParseOptions, events, parse, span_text};

let source = r#"{"answer": 42}"#;
parse(source, ParseOptions::JSON, events(|event| {
    if event.kind == EventKind::Key {
        assert_eq!(span_text(source, event.span), r#""answer""#);
    }
}));
```

`ParseOptions::JSONC` enables comments and trailing commas. The two extensions
can also be selected independently. A callback returning `()` receives
`EventKind::Error` diagnostics and continues. Return `Err` on a diagnostic
to stop at the first error. Use a custom `Sink` to observe escape spans.
See the [crate API](src/lib.rs) for details.

Run `cargo test -p swc_next_json_parser` to test the parser.
