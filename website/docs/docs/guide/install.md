---
title: Install
description: Install SWC Next for Node.js or browser WebAssembly.
---

# Install

Choose the package for your runtime. The following guides show how to parse source, walk the AST, generate code, and transform source files.

## Node.js

Install the combined package:

```sh
npm install @swc-next/core
```

It provides `parseSync`, `generateSync`, `transformSync`, and `walk`:

```js filename="index.mjs"
import { parseSync, generateSync } from "@swc-next/core";

const { program } = parseSync("const answer = 42;");
console.log(generateSync(program).code); // const answer = 42;
```

Use ESM imports, for example in an `.mjs` file. See the [Core API](/api/javascript/core) for its exports. For environments without a matching native binary, install `@swc-next/core-wasm` (or the matching `@swc-next/<pkg>-wasm` package) alongside it to enable automatic WebAssembly fallback—it is not installed by default.

## Browser WebAssembly

Install the WebAssembly package:

```sh
npm install @swc-next/core-wasm
```

Call `init()` once before parsing, transforming, or printing. It loads the WebAssembly binary bundled with the package.

```js filename="main.js"
import init, { parseSync, generateSync } from "@swc-next/core-wasm";

await init();

const { program } = parseSync("const answer = 42;");
console.log(generateSync(program).code); // const answer = 42;
```

Use a bundler that serves the package's `.wasm` asset. `@swc-next/core-wasm` also re-exports `@swc-next/walker` and works as an optional WebAssembly fallback for `@swc-next/core` in Node.js. See the [WebAssembly API](/api/javascript/core#browser-webassembly) for initialization and runtime details.

## Focused packages

Install these separately when you only need part of the pipeline. Each native package has a matching `-wasm` package for browsers and Node.js WebAssembly fallback:

| Package | WebAssembly package | Purpose | Reference |
| --- | --- | --- | --- |
| `@swc-next/parser` | `@swc-next/parser-wasm` | Parse source | [Parser API](/api/javascript/parser) |
| `@swc-next/generator` | `@swc-next/generator-wasm` | Generate source | [Generator API](/api/javascript/generator) |
| `@swc-next/transformer` | `@swc-next/transformer-wasm` | Transform source | [Transformer API](/api/javascript/transformer) |
| `@swc-next/minifier` | `@swc-next/minifier-wasm` | Minify JavaScript | [Minifier API](/api/javascript/minifier) |
| `@swc-next/walker` | — | Traverse and edit ASTs in either runtime | [Walk API](/api/javascript/walk) |
| `@swc-next/types` | — | Shared TypeScript AST declarations | [AST types](/api/javascript/types) |

Continue with [Parser](/guide/parser), [Walk](/guide/walk), [Generator](/guide/generator), and [Transformer](/guide/transformer). Examples use `@swc-next/core`; in the browser, import from `@swc-next/core-wasm` (or a focused `*-wasm` package) after calling `await init()`.
