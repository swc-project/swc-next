# Transformer tests

## Output checks

[Plug-ins](../src/plugins) can declare syntax that must disappear when they run.
The [test wrapper](../../swc/src/js/transformer/checks.rs) reparses the output
and [combines the rules](../src/checks.rs) for the requested options, even
when the file skipped lowering. Output with error diagnostics only needs to
parse. Ordinary transform calls incur no checks.

[Target tests](targets.rs) cover composition. For example, when a target lacks
both `??=` and `??`, leaving either operator fails the check. Use
[execution tests](execute.rs) for observable behavior such as how often
a computed key runs and which receiver a call sees.

## Compile tests

[Compile fixtures](compile) and [isolated examples](../examples) share the
[snapshot runner](compile.rs). Each input has an `output.js.snap` and, only
when diagnostics are expected, a `diagnostics.snap`. Preserve input whitespace
because line endings can affect parsing and spans.

The nearest `options.json` up to the fixture root replaces all parent options.
Examples supply their own options and explicitly set TypeScript and JSX so
a custom file extension cannot enable an extra transform.

```sh
cargo test --locked -p swc_next_ecma_transformer --test targets --test execute
INSTA_GLOB_FILTER='**/refresh-*/**' cargo test --locked -p swc_next_ecma_transformer --test compile
```

See the [conformance suites](../../../tasks/testsuite/README.md) for external fixtures.
