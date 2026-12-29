# swc_graphql_parser

Parse GraphQL operations, fragments, schema definitions and extensions into
events without building a tree. Tokens carry UTF-8 byte spans and grammar
roles, so callers can read the original spelling of names, literals, comments
and punctuation.

```rust
use swc_next_graphql_parser::{EventKind, SyntaxKind, events, parse, span_text};

let source = "{ title: name price }";
let mut fields = Vec::new();
parse(source, events(|event| {
    if let EventKind::Token { owner, .. } = event.kind
        && owner.parent == Some(SyntaxKind::Field)
    {
        fields.push(span_text(source, event.span));
    }
}));
assert_eq!(fields, ["name", "price"]);
```

Pass `&mut sink` to `parse` to use a custom `Sink`. The parser accepts
experimental fragment arguments, including variable definitions on fragments
and arguments on fragment spreads.

String tokens retain their source spelling. Use `decode_escape` to read one
escape from a quoted string.

The parser reports syntax errors as events and recovers from incomplete
documents. It does not validate operations against a schema. Input is limited
to `u32::MAX` bytes. Beyond 128 nested groups, the parser skips detailed
syntax roles until the group closes.

Run `cargo test -p swc_next_graphql_parser` to test the parser.
