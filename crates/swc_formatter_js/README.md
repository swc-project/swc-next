# swc_next_formatter_js

Build layout documents from JavaScript, JSX, TypeScript and TSX. The
[producer API](src/lib.rs) accepts source or an existing program that retains
the original text, comments and parentheses.

Use the [source formatter](../swc_formatter) for a string or a selection
edit. See the [formatter tests](../swc_formatter/tests) for API and fixture
coverage.

## Testing

```sh
cargo test --locked -p swc_next_formatter_js
```
