# swc_ecma_transformer

This prototype lowers JavaScript, TypeScript and JSX on a shared traversal.
It targets ES2015 and later. Output can preserve ES modules or use CommonJS,
AMD, UMD or SystemJS. Some rewrites require [runtime helpers](../../packages/helpers).
See the [design](docs/design.md) and [known limitations](docs/roadmap.md).

## Usage

Run an [example](examples) from the workspace root. Pass a file after `--`
to replace the sample. Code goes to stdout and diagnostics go to stderr.

```sh
cargo run --example logical_assignment
cargo run --example logical_assignment -- input.js > output.js
```

Examples isolate one transform. [Logical assignment](examples/logical_assignment)
lowers `??=` and leaves the resulting `??` intact. For combined transforms,
see the [Rust API and runnable example](src/lib.rs).

## Testing

```sh
cargo test --locked -p swc_next_ecma_transformer
```

See [local tests](tests/README.md) and [conformance suites](../../tasks/testsuite/README.md).
