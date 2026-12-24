---
title: Using plugins
description: Configure plugins in transformSync, understand pass scheduling, and combine plugins with mergePlugins.
---

# Using plugins

Pass plugins to `transformSync` via the `plugins` option to customize how SWC Next transforms your code:

```js
import { transformSync } from "@swc-next/core";
import { removeDebugger, stripConsole, addBanner } from "./my-plugins.js";

const output = transformSync(source, {
  filename: "app.tsx",
  plugins: [removeDebugger, stripConsole, addBanner],
});
```

Plugins run synchronously and in array order within their stage.

## Loading Wasm plugins

Load trusted Wasm plugins with `loadWasmPlugins`, then reuse the returned handles in `transformSync`.

Run this example from the repository root after building the guest. See the [styled-components build instructions](https://github.com/swc-project/swc-next/tree/main/plugins/wasm/styled-components#usage).

```js
import { readFile } from "node:fs/promises";
import { loadWasmPlugins, transformSync } from "@swc-next/core";

const [styled] = await loadWasmPlugins([{
  name: "styled-components",
  trusted: true,
  source: await readFile("target/wasm32-unknown-unknown/wasm-release/swc_next_styled_components.wasm"),
  options: { namespace: "shop" },
}]);
const sourceText = "import styled from 'styled-components'; const Button = styled.button`color: red;`;";
const { code } = transformSync(sourceText, { filename: "Button.tsx", plugins: [styled] });
```

Plugins loaded together share one Wasm instance. Use them with the binding that loaded them.
You can pass them alongside JS visitors in `plugins`, but not to `mergePlugins`.

Set `trusted: true` only for plugins you trust to return a valid AST. If any plugin omits
this field or sets it to anything other than `true`, none of the plugins are loaded.

For supported targets and recovery after a trap, see the [Transformer API reference](/api/javascript/transformer#plugins).

## How plugins are scheduled

Every plugin declares a **stage**—either `"afterParse"` (the default) or `"beforeCodegen"`—and whether it needs **semantic** scope and binding information (`semantic: true`).

```text
source ─▶ parse ─▶ [afterParse plugins] ─▶ built-in transforms ─▶ [beforeCodegen plugins] ─▶ codegen
```

- **`"afterParse"`** plugins see the original AST before built-in transforms (TypeScript erasure, JSX lowering, target downleveling).
- **`"beforeCodegen"`** plugins see the post-transform AST right before printing (TypeScript or JSX syntax remains if those transforms are disabled).

### Passes and Rust ↔ JS transfers

Because SWC Next's compiler runs in Rust while JavaScript plugins run in JS, moving the AST across the Rust ↔ JS boundary has a cost. SWC Next groups plugins into **passes** automatically:

- **Each Wasm plugin** runs directly on the Rust side at its position in the stage. It ends the current JS pass and never invokes a JS visitor.
- **Non-semantic JS plugins** in the same stage stay in the current pass and share **one** Rust ↔ JS transfer. Each plugin still runs its own AST walk in order, so one plugin's edits are visible to the next without sharing `skip()` or `stop()`.
- **Each `semantic: true` plugin** starts a **new** pass so SWC Next can recompute fresh scope and binding information after earlier edits. Any non-semantic plugins that immediately follow it in the same stage share that pass and reuse the AST already in JavaScript.

This means plugin order affects how many times the AST crosses the Rust ↔ JS boundary. For example, suppose `plainA` and `plainC` are regular plugins and `semanticB` sets `semantic: true` (all in `"afterParse"`):

```js
// 2 Rust ↔ JS transfers: [plainA] → [semanticB, plainC]
transformSync(source, {
  plugins: [plainA, semanticB, plainC],
});

// 1 Rust ↔ JS transfer: [semanticB, plainA, plainC]
transformSync(source, {
  plugins: [semanticB, plainA, plainC],
});
```

When a `semantic: true` plugin does not depend on earlier non-semantic edits, placing it before non-semantic plugins in the same stage avoids an extra AST transfer.

## Reducing traversal overhead with `mergePlugins`

Consecutive non-semantic plugins already share a single Rust ↔ JS transfer, **but each plugin still walks the entire AST from top to bottom on its own**.

Even if a plugin only handles one node type (like `DebuggerStatement`), it still has to traverse every node in the file to find matches. With 4 plugins on a 5,000-node file, SWC Next visits **20,000 nodes** (4 full walks). As you add more plugins or transform thousands of files in a build, those repeated JavaScript traversals add up quickly.

`mergePlugins` combines multiple non-semantic plugins from the same stage into **one shared walk**, so every AST node is visited **only once** (5,000 node visits instead of 20,000), dispatching only the hooks registered for that node type:

```js
import { mergePlugins, transformSync } from "@swc-next/core";

// Merge once and reuse across files in a build
const fastPlugins = mergePlugins([
  removeDebugger,
  replaceEnv,
  stripTestIds,
  rewriteImports,
]);

for (const file of files) {
  // 1 AST transfer, 1 shared walk instead of 4 separate walks
  transformSync(file.source, {
    filename: file.path,
    plugins: [fastPlugins, stripConsole],
  });
}
```

Calling `mergePlugins` once outside your transform loop also avoids re-validating and re-merging the visitor table on every file. `mergePlugins` is exported by `@swc-next/core`, `@swc-next/transformer`, and their WebAssembly packages.

### When not to merge

- **Different stages or `semantic: true`**: `mergePlugins` only accepts non-semantic JavaScript visitors from the same stage; mixing stages or passing a `semantic: true` plugin throws a `TypeError`.
- **Order-dependent rewrites**: In a merged walk, hooks from all plugins interleave on each node rather than finishing one plugin's full pass before starting the next. Keep plugins separate if the second plugin expects the first plugin's edits to be completely finished.
- **Traversal controls**: Merged plugins share one walk context, so `ctx.skip()` or `ctx.stop()` in one plugin affects the other merged plugins too.

## Next steps

- Ready to write your own plugin? See [JavaScript plugins](/guide/plugins/javascript).
- See the [Transformer API](/api/javascript/transformer#plugins) for the `JsPlugin` and `mergePlugins` signatures.
