# @swc-next/react-compiler

The React Compiler plugin for SWC Next's stable Wasm AST ABI. The package is currently private and is not published to the npm registry. Build it from this workspace to get a precompiled guest; consumers do not need Rust or a postinstall build.

For a source build, install `nightly` with `rustup toolchain install nightly --profile minimal --component rust-src`. The package rebuilds the wasm32 standard library as PIC; the host and npm consumers do not need nightly. From the workspace root:

```sh
pnpm --filter @swc-next/react-compiler build:wasm
npm pack ./packages/react-compiler
npm install --save-dev ./swc-next-react-compiler-0.11.0.tgz
```

The package entry point is the `.wasm` file. For a host that accepts a plugin path, use `require.resolve("@swc-next/react-compiler")`. To obtain its bytes in Node.js ESM:

```js
import { readFile } from "node:fs/promises";

const wasm = await readFile(new URL(import.meta.resolve("@swc-next/react-compiler")));
```

Use a `swc_next::js::wasm_plugin::WasmPluginRuntime` with PIC plugin support, before JSX or TypeScript lowering. Use `compile` for this plugin alone or `compile_plugins` to run multiple plugins in order on one AST. Each plugin is relinked with the provider into its own Wasm module before JIT. Wasmtime’s `Linker` connects the instances in one worker: they share the first module’s memory and allocator and pass AST handles without copying the AST. Older fixed-layout plugin binaries need to be rebuilt. For recursive inputs, use `WasmPluginRuntime::with_stack_size(cache_dir, 2 << 20)`; the guest uses a separate 16 MiB compiler stack. The guest cannot run with `WebAssembly.instantiate(wasm)` alone and is not a JavaScript visitor for `@swc-next/core`.

The plugin uses infer mode and targets React 19. The Wasm callback leaves the program unchanged on a conversion error; use the [Rust API](https://github.com/swc-project/swc-next/tree/main/crates/swc_ecma_react_compiler) for custom options, diagnostics and linting.
