# SWC Next React Compiler

Rust API for compiling React components and hooks in a parsed JS, JSX, TS or TSX program, before JSX or TypeScript lowering. The adapter to `swc_fork_react_compiler` neither invokes the legacy SWC parser nor prints and reparses the program.

Use `transform(&mut ast, default_plugin_options())` for the transform result and diagnostics, or `lint` for diagnostics without modifying the program. Keep parser comments enabled for suppression directives. The separately packaged [@swc-next/react-compiler Wasm plugin](../../packages/react-compiler) uses the same Rust API.

To compile one source file, run the example. It writes code to stdout and diagnostics to stderr:

```sh
cargo run --locked -p swc_next_ecma_react_compiler --example react_compiler -- path/to/file.tsx
```

Run `cargo test --locked -p swc_next_ecma_react_compiler` for native tests. The [fixture suite](tests/fixture) includes all 25 inputs from the original SWC frontend plus typed-chain, module-interop and function-signature regressions. See the [fixture notes](tests/README.md) for frontend differences and the Wasm conformance test.
