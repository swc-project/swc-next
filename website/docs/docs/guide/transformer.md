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

## Source maps and diagnostics

Enable `sourceMap` to generate a Source Map v3 object alongside the transformed code. Syntax and transform diagnostics are returned in `diagnostics` rather than thrown:

```js
import { transformSync } from "@swc-next/core";

const { code, map, diagnostics } = transformSync("const answer: number = 42;", {
  filename: "answer.ts",
  sourceMap: true,
});

if (diagnostics.length > 0) {
  console.error(diagnostics);
}
```

## Reference

See the [Transformer API](/api/javascript/transformer) for all options, including `typescript`, `jsx`, `decorators`, `module`, `features`, `assumptions`, `polyfill`, `comments`, and nested `parser` / `generator` settings.
