# swc_ecma_transformer

AST transformations for SWC Next, including TypeScript lowering and class
static blocks. See the [transformer API](src/lib.rs) for options.

## Usage

Run an [example](examples) from the workspace root. Pass a file after `--`
to replace the sample. Code goes to stdout and diagnostics go to stderr.

```sh
cargo run --example logical_assignment
cargo run --example logical_assignment -- input.js > output.js
```

Examples isolate one transform. [Logical assignment](examples/logical_assignment)
lowers `??=` and leaves the resulting `??` intact.

## Testing

```sh
cargo test --locked -p swc_next_ecma_transformer
```

See [local tests](tests/README.md) and [conformance suites](../../tasks/testsuite/README.md).
