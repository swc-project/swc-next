---
title: Transformer
description: Transform TypeScript, JSX, modules, and modern JavaScript syntax.
---

# Transformer

Use `transformSync` to compile TypeScript, JSX, decorators, modules, and modern ECMAScript syntax directly from source to output code. Import it from `@swc-next/core`, the focused `@swc-next/transformer` package, or the initialized browser package.

## Transform TypeScript and JSX

Pass `filename` to infer the parser language and source type automatically. TypeScript and JSX transforms are enabled by default for matching extensions:

```js
import { transformSync } from "@swc-next/core";

const output = transformSync(
  "export const Greeting = (props: { name: string }) => <h1>{props.name}</h1>;",
  { filename: "Greeting.tsx" },
);

console.log(output.code);
```

## Target environments and modules

Lower newer ECMAScript syntax with `target`, and convert ES modules with `module`:

```js
import { transformSync } from "@swc-next/core";

const output = transformSync("export const value = input?.name ?? 'anonymous';", {
  transformer: {
    target: "es2019",
    module: "commonjs",
  },
});

console.log(output.code);
```

`target` accepts an ES edition (`"es2015"`–`"es2026"`, `"esnext"`), a Browserslist query or query list, or an engine version map such as `{ node: "18" }`.

## JavaScript plugins

Pass synchronous AST plugins via `plugins` to inspect or rewrite nodes during transformation:

```js
import { transformSync } from "@swc-next/core";

const output = transformSync("const answer: number = 42; debugger;", {
  filename: "input.ts",
  plugins: [
    {
      name: "remove-debugger",
      visitor: {
        DebuggerStatement(_node, ctx) {
          if (ctx.index !== null) ctx.remove();
          else ctx.replace({ type: "EmptyStatement" });
        },
      },
    },
  ],
});

console.log(output.code); // const answer = 42;
```

By default, plugins run at `stage: "afterParse"`, before built-in transforms such as TypeScript erasure and JSX lowering. Set `stage: "beforeCodegen"` to run after built-in transforms, just before code generation. See [Using plugins](/guide/plugins/using-plugins) for scheduling and `mergePlugins`, and [JavaScript plugins](/guide/plugins/javascript) for authoring plugins and semantic scope access.

## Source maps and diagnostics

Enable `sourceMap` to generate a Source Map v3 object alongside the transformed code. If the transform succeeds with warnings, hints, or informational diagnostics, they are returned in `diagnostics`. Error diagnostics still throw a `SyntaxError` with the full list on `error.diagnostics`:

```js
import { transformSync } from "@swc-next/core";

const { code, map, diagnostics } = transformSync("const answer: number = 42;", {
  filename: "answer.ts",
  sourceMap: true,
});

if (diagnostics) {
  console.warn(diagnostics);
}
```

## Reference

See the [Transformer API](/api/javascript/transformer) for all options, including `typescript`, `jsx`, `decorators`, `module`, `features`, `assumptions`, `polyfill`, `comments`, `plugins`, and nested `parser` / `generator` settings.
