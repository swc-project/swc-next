# swc_markup_parser

Parse HTML, XML, Vue single-file components, Astro, Svelte and Angular templates
as source-ordered events. Tokens cover the entire UTF-8 input, including a
leading BOM, whitespace, comments and malformed text. Balanced regions identify
elements, attributes, interpolations and control flow.

```rust
use swc_next_markup_parser::{EventKind, ParseOptions, TokenKind, parse, span_text};

let source = "<template><p>{{ title }}</p></template>";
let mut expressions = Vec::new();
parse(source, ParseOptions::VUE, |event| {
    if event.kind == EventKind::Token(TokenKind::Expression) {
        expressions.push(span_text(source, event.span));
    }
});
assert_eq!(expressions, [" title "]);
```

Use `Dialect::from_path` to infer a dialect, including Angular for
`.component.html` and XML for standalone SVG, MathML and XHTML. HTML and
component templates track embedded SVG and MathML namespaces while retaining
the surrounding template syntax.

Use `parse_fragment` for template contents outside a Vue component or Astro
file. Both entry points accept closures. Use `parse_with` or
`parse_fragment_with` for a custom `Sink`.

The parser preserves source order and omitted end tags. It does not construct
a browser DOM, validate XML schemas, resolve entities or check embedded code.
Scripts, styles and custom Vue blocks keep their source text. Expressions use
lexical boundaries and can contain nested markup in Astro children.

Errors are events. The parser closes unfinished regions at EOF and preserves
the remaining source as an invalid token at the nesting limit of 256. Inputs
are limited to `u32::MAX` bytes.

Run `cargo test --locked -p swc_next_markup_parser` to test the parser.
