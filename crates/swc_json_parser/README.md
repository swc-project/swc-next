# swc_next_json_parser

Stream JSON and JSONC tokens with their original spelling. Use
[the parser API](src/lib.rs) to inspect numbers without losing precision,
collect diagnostics or stop at the first syntax error.

Whitespace between tokens stays in the source.

## Testing

```sh
cargo test --locked -p swc_next_json_parser
```
