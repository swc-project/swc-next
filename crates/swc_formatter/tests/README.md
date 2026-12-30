# Formatter tests

Use [API tests](api.rs) for option handling, selection boundaries and errors.
Use [fixtures](fixtures) when source, options and expected output describe
the whole case. The nearest `options.json` replaces inherited options.

```sh
cargo test --locked -p swc_next_formatter --features serde --test api --test fixtures
```

JavaScript and TypeScript fixtures compare source and AST entry points,
check document encoding, reparse output and test comment counts and
second-pass stability. A stable result can still change a directive target.
The [directive checker](../README.md#checking-directive-targets) tests that
separately.

The [plugin tests](../../../npm/formatter-prettier-plugin/README.md#testing)
exercise the JavaScript host. Use the [conformance runner](../../../tasks/testsuite/README.md#formatter-conformance)
to compare upstream snapshots.
