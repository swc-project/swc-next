# swc_yaml_parser

Parse YAML into a stream of events without building a tree. Each event carries
UTF-8 byte offsets into the source, so callers can read the original spelling
of scalars, comments, tags, anchors, and aliases.

```rust
use swc_next_yaml_parser::{EventKind, events, parse, span_text};

let source = "items: [tea, coffee]\n";
let mut values = Vec::new();
parse(source, events(|event| {
    if matches!(event.kind, EventKind::Scalar(_)) && !event.is_key {
        values.push(span_text(source, event.span));
    }
}));
assert_eq!(values, ["tea", "coffee"]);
```

Pass `&mut sink` to `parse` to use a custom `Sink`.

The parser accepts incomplete documents and closes open collections at document
boundaries and end of input. It does not validate YAML, resolve tags, or decode
scalar values. Input is limited to `u32::MAX` bytes.

Run `cargo test -p swc_next_yaml_parser` to test the parser.
