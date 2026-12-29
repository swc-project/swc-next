# Markdown parser

`swc_next_markdown_parser` emits source-backed Markdown events for highlighters
and formatters. The API is experimental.

```rust
use swc_next_markdown_parser::{EventKind, ParseOptions, SyntaxKind, events, parse, span_text};

let source = "[guide][docs]\n\n[docs]: /start";
parse(source, ParseOptions::default(), events(|event| {
    if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
        let entry = event.reference_definition().unwrap();
        assert_eq!(span_text(source, entry.definition.destination), "/start");
    }
}));
```

The parser buffers block boundaries and definitions, then resolves inline
content in source order. The first matching definition wins. Events expose
UTF-8 byte spans, punctuation and field roles, logical lines, and mappings
back to the original source, including container prefixes and line endings.
Code blocks retain their original body lines. Consumers can borrow contiguous
source, request normalized text, or build an offset map on demand.

Pass a custom `Sink` to `parse` to consume completed blocks and definitions.
Sinks can independently request syntax events and retained inline groups.
Disabling both skips inline parsing. The `events` adapter receives no
entity tokens. Set `Sink::ENTITY_EVENTS` to `true` on a custom sink to emit
character references as separate tokens without splitting retained inline text.

The parser starts with plain Markdown. Set `options.syntax.extensions` to
`Extensions::GFM` for tables, task lists, bare links and strikethrough.
Customize individual fields for either Markdown or MDX.

Set `Syntax::dialect` to `Dialect::Mdx` to recognize JSX, JavaScript
expressions, comments, and module declarations. MDX events retain their source
ranges and leave embedded code available to the host. The `mdx` Cargo feature
is enabled by default. Set `default-features = false` on the parser dependency
to omit MDX and the JavaScript parser.
Resource limits produce recovery events. Full CommonMark and GFM
conformance is under development.

Run `cargo test -p swc_next_markdown_parser` to test the default build. Add
`--no-default-features` to test without MDX.
