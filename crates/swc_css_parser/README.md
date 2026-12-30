# swc_next_css_parser

Read CSS, PostCSS, SCSS and Less as tokens and nested regions. Use
[the parser API](src/lib.rs) to locate declarations or inspect individual
values while preserving whitespace, comments and malformed text.

Property validation and preprocessor evaluation belong to the caller.
Indented Sass is unsupported.

## Testing

```sh
cargo test --locked -p swc_next_css_parser
```
