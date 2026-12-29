---
title: Core
description: Core package exports for Node.js and browser WebAssembly.
---

# Core

The core packages provide synchronous parsing, code generation, and source transformation with the same function signatures and option types in Node.js and browsers.

## Packages

| Package | Runtime | Initialization |
| --- | --- | --- |
| `@swc-next/core` | Node.js | Ready after import |
| `@swc-next/core-wasm` | Browser & Node.js WebAssembly | Await the default `init()` export in browsers (synchronous in Node.js) |

## Exports

| Export | Purpose | Reference |
| --- | --- | --- |
| `parseSync(source, options?)` | Parse source text into a program, comments, and diagnostics | [Parser](/api/javascript/parser) |
| `generateSync(program, options?)` | Generate a `{ code }` result from a program | [Generator](/api/javascript/generator) |
| `transformSync(source, options?)` | Parse, transform, and print JavaScript or TypeScript source | [Transformer](/api/javascript/transformer) |
| `loadWasmPlugins(plugins)` | Asynchronously instantiate trusted Wasm plugins for reuse in synchronous transforms | [Using plugins](/guide/plugins/using-plugins#loading-wasm-plugins) |
| `mergePlugins(plugins)` | Combine non-semantic plugins in the same stage into one walk to reduce traversal overhead | [Using plugins](/guide/plugins/using-plugins#reducing-traversal-overhead-with-mergeplugins) |
| `walk(root, hooks, state?)` | Traverse and edit an AST synchronously | [Walk](/api/javascript/walk) |
| `langFromPath(path)` | Infer the parser language from a file path | [Parser helpers](/api/javascript/parser#path-helpers) |
| `sourceTypeFromPath(path)` | Infer the source type from a file path | [Parser helpers](/api/javascript/parser#path-helpers) |

`walk`, `createWalker`, and `visitorKeys` are re-exported by both `@swc-next/core` and `@swc-next/core-wasm`, or can be imported directly from `@swc-next/walker` without initializing WebAssembly.

## Browser WebAssembly

The browser package includes the WebAssembly binary and its JavaScript bindings. Its default export initializes the binding:

```ts
export default function init(): Promise<void>;
```

Await `init()` before calling `parseSync`, `generateSync`, or `transformSync`. It loads the bundled `.wasm` file; after successful initialization, subsequent calls are idempotent no-ops. Serve the package with a bundler that resolves its WebAssembly asset.

Parsing, transforming, and printing are synchronous after initialization. Run substantial workloads in a worker to keep the interface responsive.

## Type imports

Import types alongside the functions they configure:

```ts
import { parseSync, type ParseApiOptions } from "@swc-next/core";

const options = {
  lang: "ts",
  comments: "all",
} satisfies ParseApiOptions;

const result = parseSync("const answer: number = 42;", options);
```

`satisfies` checks option names and values while preserving their inferred types. The WebAssembly package exports the same types from `@swc-next/core-wasm`. Both packages also re-export [AST node types](/api/javascript/types), such as `Program` and `Node`.
