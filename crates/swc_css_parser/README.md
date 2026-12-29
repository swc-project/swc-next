# swc_css_parser

Parse CSS, SCSS and Less as source-ordered events without building a syntax tree.
Tokens cover the entire input, including the leading BOM, whitespace, comments,
escapes and malformed text. Balanced regions identify rules, selectors,
declarations and component values. Spans are half-open UTF-8 byte ranges.

```rust
use swc_next_css_parser::{EventKind, ParseOptions, TokenKind, events, parse, span_text};

let source = "a { width: 2.5rem }";
let mut lengths = Vec::new();
parse(source, ParseOptions::CSS, events(|event| {
    if event.kind == EventKind::Token(TokenKind::Dimension) {
        lengths.push(span_text(source, event.span));
    }
}));
assert_eq!(lengths, ["2.5rem"]);
```

Use `ParseOptions::CSS` for standard CSS and WXSS. `ParseOptions::POSTCSS`
also accepts plugin syntax such as root declarations, computed URLs and
nested properties. `ParseOptions::SCSS` and `ParseOptions::LESS` recognize
line comments, variables and interpolations. Interpolations inside strings
and unquoted URLs stay in the enclosing token. `Dialect::from_extension`
maps lowercase file extensions to the corresponding grammar.

Pass `&mut sink` to `parse` to use a custom `Sink`. Errors are events.
The parser continues after malformed input and closes open regions at EOF.
It tracks up to 128 nested groups and buffers the ambiguous prefix of a
declaration or nested rule. Input is limited to `u32::MAX` bytes.

This is a structural parser. It does not validate property grammars, selector
validity or browser support. Unknown at-rule bodies contain component values.
Preprocessor expressions are component values. The parser does not evaluate
them or load imports. Indented Sass is unsupported.

Run `cargo test --locked -p swc_next_css_parser` to test the parser.
