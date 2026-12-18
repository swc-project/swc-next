# Formatter tests

`api.rs` covers public options, parser configuration, and errors. Local fixtures live under `fixtures/<language>/<syntax>/`, with expected output in adjacent `.snap` files. The nearest `options.json` contains an array of `swc_next_formatter::js::JsFormatterConfig` records and replaces ancestor option sets.

Use a fixture when the source, options, and expected text describe the whole case. Invariants that require changing internal state belong with the rule that owns them in `swc_formatter_js`. For example, advancing the comment cursor can change which comments are emitted while the operand protected by `prettier-ignore` stays the same. The [shared test helpers](../../swc_formatter_js/src/formatter/test_support.rs) exercise these decisions against a fixed syntax tree.

JS and TS fixtures check source and AST entry-point consistency, document encoding and decoding, output parsing, comment counts, and second-pass idempotency. Parsing and comment counts alone do not establish semantic equivalence.

The [Prettier plugin conformance runner](../../../npm/formatter-prettier-plugin/test/prettier-plugin-conformance.js) also uses the JSON and JSONC fixtures to compare both document printers and Prettier's built-in formatters.

```sh
cargo test -p swc_next_formatter --features serde --test api --test fixtures --locked
```

Upstream Prettier compatibility is covered by the [testsuite conformance runner](../../../tasks/testsuite).
