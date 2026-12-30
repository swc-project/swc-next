# swc_next_formatter_toml

Format TOML files, selections and embedded documents with the [Rust API](src/lib.rs).
The default settings preserve literal spelling and keep TOML 1.0 inputs compatible
with 1.0. Formatting keeps keys in source order. It checks syntax and leaves
definition conflicts and value validation to the caller.

The [Prettier plugin](../../npm/formatter-prettier-plugin) and its
conformance suite use the same Prettier layout settings.

## Testing

```sh
cargo test --locked -p swc_next_formatter --test api toml
cargo run --locked -p testsuite --bin formatter --profile conformance -- --toml
```
