# swc_next_toml_parser

Read TOML 1.0 and 1.1 as source tokens, nested regions and diagnostics.
Use the [parser API](src/lib.rs) to highlight incomplete input, inspect an
original spelling or stop at the first syntax error.

Callers handle value decoding, calendar validation and conflicts between definitions.

## Testing

```sh
cargo test --locked -p swc_next_toml_parser
```
