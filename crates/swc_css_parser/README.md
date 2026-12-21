# swc_css_parser

Parse CSS, SCSS and Less as source-ordered events without building a syntax tree.
Tokens cover the entire input, including the leading BOM, whitespace, comments,
escapes and malformed text. Balanced regions identify rules, selectors,
declarations and component values. Spans are half-open UTF-8 byte ranges.

```rust
use swc_next_css_parser::{EventKind, TokenKind, parse, span_text};

let source = "a { width: 2.5rem }";
let mut lengths = Vec::new();
parse(source, |event| {
    if event.kind == EventKind::Token(TokenKind::Dimension) {
        lengths.push(span_text(source, event.span));
    }
});
assert_eq!(lengths, ["2.5rem"]);
```

`parse` and `parse_with` always use CSS. Use `Dialect::Scss.parse(source, emit)`
or `Dialect::Less.parse_with(source, sink)` for a preprocessor. These dialects
recognize line comments, variables and interpolations. Interpolations inside
strings and unquoted URLs stay in the enclosing token. `Dialect::from_extension`
maps `wxss`, `pcss` and `postcss` to standard CSS.

Use `parse_postcss` for stylesheets that also contain plugin syntax such as
root declarations, computed URLs or nested properties. It emits the same
event types. The CSS entry points retain their own grammar and diagnostics.

Use `parse_with` or `parse_postcss_with` for a custom `Sink`. Errors are events.
The parser continues after malformed input and closes open regions at EOF.
It tracks up to 128 nested groups and buffers the ambiguous prefix of a
declaration or nested rule. Input is limited to `u32::MAX` bytes.

This is a structural parser. It does not validate property grammars, selector
validity or browser support. Unknown at-rule bodies contain component values.
Preprocessor expressions are component values. The parser does not evaluate
them or load imports. Indented Sass is unsupported.

Run `cargo test --locked -p swc_next_css_parser` to test the parser.
