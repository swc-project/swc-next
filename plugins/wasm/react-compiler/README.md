# @swc-next/react-compiler (`swc_next_ecma_react_compiler`)

React Compiler transform and stable-API Wasm plugin for the SWC Next AST, compiling React components and hooks in parsed JS, JSX, TS or TSX programs before JSX or TypeScript lowering. The adapter to `swc_fork_react_compiler` neither invokes the legacy SWC parser nor prints and reparses the program.

## Wasm plugin

The npm package is currently private and is not published to the npm registry. Build it from this workspace to get a precompiled guest; consumers do not need Rust or a postinstall build.

For a source build, install `nightly` with `rustup toolchain install nightly --profile minimal --component rust-src`. The package rebuilds the wasm32 standard library as PIC; the host and npm consumers do not need nightly. From the workspace root:

```sh
pnpm --filter @swc-next/react-compiler build:wasm
npm pack ./plugins/wasm/react-compiler
npm install --save-dev ./swc-next-react-compiler-0.11.0.tgz
```

The package entry point is the `.wasm` file. For a host that accepts a plugin path, use `require.resolve("@swc-next/react-compiler")`. To obtain its bytes in Node.js ESM:

```js
import { readFile } from "node:fs/promises";

const wasm = await readFile(new URL(import.meta.resolve("@swc-next/react-compiler")));
```

Use a `swc_next::js::wasm_plugin::WasmPluginRuntime` with PIC plugin support, before JSX or TypeScript lowering. Use `compile` for this plugin alone or `compile_plugins` to run multiple plugins in order on one AST. Each plugin is relinked with the provider into its own Wasm module before JIT. Wasmtime’s `Linker` connects the instances in one worker: they share the first module’s memory and allocator and pass AST handles without copying the AST. Older fixed-layout plugin binaries need to be rebuilt. For recursive inputs, use `WasmPluginRuntime::with_stack_size(cache_dir, 2 << 20)`; the guest uses a separate 16 MiB compiler stack. The guest cannot run with `WebAssembly.instantiate(wasm)` alone and is not a JavaScript visitor for `@swc-next/core`.

The Wasm guest uses infer mode, targets React 19, and leaves the program unchanged on a conversion error.

## Rust API

Use `transform(&mut ast, default_plugin_options())` for custom options, transform results, and diagnostics, or `lint` for diagnostics without modifying the program. Keep parser comments enabled for suppression directives.

To compile one source file, run the example. It writes code to stdout and diagnostics to stderr:

```sh
cargo run --locked -p swc_next_ecma_react_compiler --example react_compiler -- path/to/file.tsx
```

## Testing

Run `cargo test --locked -p swc_next_ecma_react_compiler` for native tests. The [fixture suite](tests/fixture) includes all 25 inputs from the original SWC frontend plus typed-chain, module-interop and function-signature regressions. See the [fixture notes](tests/README.md) for frontend differences and the Wasm conformance test.
