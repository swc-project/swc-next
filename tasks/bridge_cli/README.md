# Bridge CLI

Builds Wasm components and generates their JavaScript bindings.

For a custom output directory, run from the workspace root:

```sh
cargo run --locked -p bridge_cli -- build core --output-dir target/wasm-package/core --profile wasm-release
```

The `wasm32-unknown-unknown` Rust target is required. Replace `core` with
`parser`, `generator`, `formatter`,
`formatter-prettier-plugin`, or `playground` for another component. Trailing Cargo build
options, including `--profile` and `--target-dir`, are forwarded to the Wasm build.

This generates bindings and Wasm files; assembling the publishable `*-wasm`
packages is handled by `scripts/wasm-package/cli.mjs` (`pnpm prepare:wasm`).

### JavaScript host imports

A workspace crate can provide a Wasm import module in its own Cargo manifest:

```toml
[package.metadata.swc-bridge.imports]
example_host = ["src/host.mjs"]
```

The key matches the Rust `wasm_import_module` name. When the compiled component
imports that module, the CLI includes the listed files in order in its generated
runtime. Paths are relative to the declaring `Cargo.toml`; the files share the
runtime's module scope and must export the names imported by Wasm. Modules the
component does not import are not included.

This is separate from `wasm.bindings` in a component's `package.json`, which
replaces generated JS wrappers for Wasm **exports**. Multiple exports can point
to the same source file; the CLI includes that file only once.
