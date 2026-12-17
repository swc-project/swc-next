# Markdown parser

`swc_next_markdown_parser` emits source-backed Markdown events for highlighters
and formatters. The API is experimental.

```rust
use swc_next_markdown_parser::{EventKind, ParseOptions, SyntaxKind, parse, span_text};

let source = "[guide][docs]\n\n[docs]: /start";
parse(source, ParseOptions::default(), |event| {
    if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
        let entry = event.reference_definition().unwrap();
        assert_eq!(span_text(source, entry.definition.destination), "/start");
    }
});
```

The parser buffers block boundaries and definitions, then resolves inline
content in source order. The first matching definition wins. Events expose
UTF-8 byte spans, punctuation and field roles, logical lines, and mappings
back to the original source, including container prefixes and line endings.
Use `parse_with` and a `Sink` to consume completed blocks and inline groups.

The default dialect supports tables, task lists, front matter and fenced code.
The extended dialect adds alerts, description lists, footnote references and
inline math. Resource limits produce recovery events. Full CommonMark and GFM
conformance is under development.

Run `cargo test -p swc_next_markdown_parser` to test the crate.
