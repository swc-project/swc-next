# @swc-next/react-compiler (`swc_next_ecma_react_compiler`)

React Compiler transform and Wasm plugin for SWC Next's flat AST. Compiles React components and hooks in parsed JS, JSX, TS, and TSX programs before JSX or TypeScript lowering. See the [Rust API](src/lib.rs) for options, `transform`, and `lint`.

## Usage

### Wasm plugin

Building the Wasm guest requires the `nightly` toolchain with `rust-src` (`rustup toolchain install nightly --profile minimal --component rust-src`):

```sh
cargo +nightly rustc -Zbuild-std=std,panic_abort --locked -p swc_next_ecma_react_compiler --lib --crate-type cdylib \
  --config 'target.wasm32-unknown-unknown.rustflags=["-Crelocation-model=pic"]' \
  --target wasm32-unknown-unknown --profile wasm-release -- \
  -Clink-arg=--shared -Clink-arg=-Bsymbolic \
  -Clink-arg=--export-if-defined=__wasm_call_ctors
```

The package entry point is `dist/react-compiler.wasm`. Load its bytes from Node.js ESM and run it through `swc_next::js::wasm_plugin::WasmPluginRuntime`:

```js
import { readFile } from "node:fs/promises";

const wasm = await readFile(new URL(import.meta.resolve("@swc-next/react-compiler")));
```

### Rust example

Compile a single file (code to stdout, diagnostics to stderr):

```sh
cargo run --locked -p swc_next_ecma_react_compiler --example react_compiler -- path/to/file.tsx
```

## Limitations

- The npm package is currently private and not published to the registry.
- The Wasm guest runs in `infer` mode targeting React 19 and leaves the program unchanged on conversion errors; use the Rust API for custom options and diagnostics.
- The Wasm guest requires `WasmPluginRuntime`; it cannot run with `WebAssembly.instantiate` alone and is not a JavaScript visitor for `@swc-next/core`.
- Keep parser comments enabled when using suppression directives.

## Testing

Build the Wasm guest above, then run the unit and Wasm snapshot tests (`tests/swc/`, `tests/fixtures/`):

```sh
cargo test --locked -p swc_next_ecma_react_compiler
```

Set `REACT_COMPILER_WASM` to test a specific `.wasm` binary.
