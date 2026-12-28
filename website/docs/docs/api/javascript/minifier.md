---
title: Minifier
description: minifySync inputs, compression and mangling options, source maps, and diagnostics.
---

# Minifier

:::warning
The minifier is under active development. Its optimizations, behavior, and options are incomplete and may change.
:::

`minifySync` parses, minifies, and prints JavaScript source in a single call. It is exported by `@swc-next/minifier`.

## Signature

```ts
declare function minifySync(
  source: string,
  options?: MinifyApiOptions | undefined | null,
): JsOutput;
```

`source` is JavaScript source. TypeScript and JSX are not supported; remove them with [`transformSync`](/api/javascript/transformer) first. Omitting `options` or passing `null` uses the defaults below. Minification is synchronous.

Syntax, semantic, and configuration errors throw a `DiagnosticError` (`SyntaxError` with `diagnostics` attached). Invalid option types or unknown option fields throw a `TypeError`.

Options encoding is not reentrant. Option getters and `Proxy` traps must not call `minifySync` again while it is encoding options.

```js
import { minifySync } from "@swc-next/minifier";

const { code } = minifySync("export function add(first, second) { return first + second; }");
// export function add(n,r){return n+r}
```

## Assumptions

The minifier uses the same assumptions as the [SWC v1 minifier](https://swc.rs/docs/configuration/minification#assumptions):

- Temporal dead zone (TDZ) violations do not occur. The minifier can remove code whose only effect is a TDZ `ReferenceError`. For example, `unused` removes a `let` binding that is only written, together with its writes, even if a write could run before the declaration.
- Converting the value of a computed key in an object literal or a class to a property key runs no code and does not throw, and the computed key of a static class member is not `"prototype"`. For example, `unused` changes an unused `class C { [key]() {} }` to `key`. Do not use an object with a `toString`, `valueOf`, or `Symbol.toPrimitive` method that has side effects as such a key.
- A read of a global variable has no side effects. For example, `collapseVars` moves a value past a read of `console`. Do not define a variable on `globalThis` with a getter that has side effects.
- Code does not change globals or their properties through the global object, as in `globalThis.x = value`, `globalThis.console.log = f`, or `Object.assign(globalThis, values)`. The minifier does not keep the evaluation order of such a change and a read of the same global or property, such as `x` or `console.log`.
- Code outside the program, such as another script or code that an indirect `eval` runs, does not define or assign a global that the program reads while the program runs, also during an `await`. The host does not change the value of such a global during a call either, as the browser does for `scrollY` when a call scrolls the page. For example, `collapseVars` changes `const value = load(); use(value)` to `use(load())` when `use` is a global, so `use` is read before `load()` runs. The minifier also does not keep the order of the `ReferenceError` from a missing global and the code before it. It keeps this order only for code that is written in the block of a `try` statement with a `catch` clause, including functions written in the block. It does not keep it for a function written outside the block, even when `reduceFuncs` moves the function body into the block. With `pristineGlobals`, it also does not keep it for the standard globals that the option assumes, such as `BigInt`, even in the block.

## MinifyApiOptions

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `filename` | `string` | `undefined` | Infer `parser.sourceType` with [`sourceTypeFromPath`](/api/javascript/parser#path-helpers) when omitted, and set the `sources` entry of the generated source map (defaults to `"input.js"`). |
| `sourceMap` | `boolean` | `false` | Emit a Source Map v3 object in `output.map`. |
| `comments` | `"all" \| "none"` | `"none"` | Preserve or strip comments in the generated output. When `parser.comments` is omitted, `"all"` parses all comments and `"none"` still reads optimizer annotations such as `/*#__PURE__*/`. |
| [`parser`](#parser) | [`ParserConfig`](/api/javascript/parser#parseapioptions) | `{}` | Override parser source type, language, comments, parentheses, or semantic checks. |
| [`minifier`](#minifierconfig) | `MinifierConfig` | `{}` | Configure compression and name mangling. |
| `generator` | [`GeneratorConfig`](/api/javascript/generator#generateapioptions) | `{ minify: true }` | Configure code generation formatting. Defaults `minify` to `true`; pass `generator: { minify: false }` for formatted output. |

### parser

Type: `ParserConfig`

Accepts the same fields as [`ParseApiOptions`](/api/javascript/parser#parseapioptions) except `errorRecovery` and `semantic`:

- `sourceType` resolves in order: explicit `parser.sourceType`, [`sourceTypeFromPath`](/api/javascript/parser#path-helpers) on `filename`, then `"unambiguous"`.
- `lang` defaults to `"js"` and is not inferred from `filename`.
- `preserveParens` defaults to `false`.
- `comments` overrides parser comment collection when set; when omitted, `comments: "all"` collects all comments and `comments: "none"` still reads optimizer annotations such as `/*#__PURE__*/`.
- `semanticErrors` defaults to `false`; when `true`, semantic early errors throw a `DiagnosticError` before minification.

## MinifierConfig

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `target` | `MinifyTarget` | `"es2019"` | Limit the syntax compression can introduce. Accepts `"es5"`, `"es2015"` through `"es2026"`, and `"esnext"`. Existing input syntax can require a newer target. |
| [`define`](#define) | `Record<string, string>` | `{}` | Replace unshadowed global identifiers, static property chains (including `import.meta.*` and computed string reads), and `typeof` expressions with parsed JavaScript expressions before compression and mangling. |
| `keepClassNames` | `boolean` | `false` | Keep class names during compression and mangling. |
| `keepFnNames` | `boolean` | `false` | Keep function and method names during compression and mangling. |
| `topLevel` | `boolean` | `false` | Optimize and mangle top-level bindings too. Exported names are kept. Always on when parsed as `"module"`. |
| [`compress`](#compress) | `boolean \| CompressConfig` | `true` | `false` disables compression. `true` uses the default options. |
| [`mangle`](#mangle) | `boolean \| MangleConfig` | `true` | `false` disables name mangling. `true` uses the default options. |

### define

Type: `Record<string, string>`

Default: `{}`

Replaces unshadowed global identifiers, static property chains (including `import.meta.*` and computed string reads such as `process.env["NODE_ENV"]`), and `typeof` expressions with parsed JavaScript expressions before compression and mangling. Matches [`transformer.define`](/api/javascript/transformer#define).

Values are parsed as JavaScript expressions rather than raw strings, so string literal replacements must be quoted (for example `JSON.stringify("production")`). Invalid define keys or unparseable expression values throw a `DiagnosticError`.

```js
import { minifySync } from "@swc-next/minifier";

const { code } = minifySync(
  "if (process.env.NODE_ENV !== 'production') console.log('debug');",
  {
    minifier: {
      define: { "process.env.NODE_ENV": JSON.stringify("production") },
    },
  },
);
// ""
```

### compress

Boolean options default to `true` unless noted.

| Option | Type | Behavior |
| --- | --- | --- |
| `arrows` | `boolean` | Shorten arrow functions and object methods that only return a value. |
| `blocks` | `boolean` | Remove empty statements and unnecessary blocks. |
| `booleans` | `boolean` | Shorten boolean literals. |
| `collapseVars` | `boolean` | Move single-use local values and assignments into their next read. |
| `comparisons` | `boolean` | Shorten comparisons whose operand types permit it. Assume that no value is `document.all`. |
| `conditionals` | `boolean` | Shorten conditional statements and expressions. Restore optional chains and nullish coalescing from strict null and undefined checks at ES2020, and logical assignments at ES2021. |
| `constToLet` | `boolean` | Change `const` declarations that nothing assigns to `let`. |
| `deadCode` | `boolean` | Remove code that never runs: branches whose condition is known to be truthy or falsy, loops whose condition is a falsy constant, and statements after jumps. The side effects of a removed condition stay. |
| `directives` | `boolean` | Remove `"use strict"` directives that have no effect. |
| `dropConsole` | `boolean` | Replace calls of global `console` methods with `undefined`, without evaluating their arguments. Defaults to `false`. |
| `dropDebugger` | `boolean` | Remove `debugger` statements. |
| `evaluate` | `boolean` | Fold constant expressions when the result is shorter. |
| `globalDefs` | `boolean` | Shorten the unshadowed global constants `undefined`, `Infinity`, and `NaN`. |
| `hoistFuns` | `boolean` | Move function declarations before the statements they separate. |
| `hoistVars` | `boolean` | Replace `var` declarations in functions with assignments when that is shorter. Defaults to `false`. |
| `ifReturn` | `boolean` | Shorten conditional returns and remove redundant trailing returns. |
| `iifeParams` | `boolean` | Remove trailing parameters of immediately called function expressions that are unused or receive no argument. |
| `inline` | `boolean` | Replace calls of functions that only return a value with the value. |
| `joinVars` | `boolean` | Join adjacent declarations of the same kind. With `sequences` and `pristineGlobals`, also move the property assignments that follow a declaration into its object literal initializer. |
| `keepFargs` | `boolean` | Keep unused trailing parameters of functions that are not called immediately. |
| `loops` | `boolean` | Shorten loops, such as `while (true)` to `for (;;)`. |
| `negateIife` | `boolean` | Negate immediately invoked function expressions in statement position. |
| `pristineGlobals` | `boolean` | Assume standard global constructors and prototypes, and `console` methods that the program does not assign directly. Drop redundant `new`, remove unused `new Map()`, `new Set()`, `new WeakMap()`, and `new WeakSet()` without arguments when `target` is ES2015 or later, remove unused `Object.keys` calls on object and array literals, allow `collapseVars` to move values past property reads such as `console.error`, and allow `unused` to remove writes to named properties of unused local functions. |
| `properties` | `boolean` | Shorten property names, such as `a["b"]` to `a.b`. |
| `pureFuncs` | `string[]` | Functions, such as `Math.floor`, whose calls have no side effects when their values are unused. Defaults to none. |
| `reduceFuncs` | `boolean` | Move single-use local functions to their only reference. |
| `reduceVars` | `boolean` | Inline safe local constants and `this` aliases (`var self = this`) when the replacement is shorter. Reads of top-level and exported `const` bindings also take their values, and those declarations stay. |
| `sequences` | `boolean` | Join expression statements with comma operators. |
| `sideEffects` | `boolean` | Remove unused computations that have no side effects. |
| `typeofs` | `boolean` | Shorten `typeof` comparisons with `"undefined"`. |
| `unused` | `boolean` | Remove unused local declarations, unused function and class expression names, unused `catch` bindings, and write-only `var` and `let` bindings, and keep the side effects of their initializers and written values. |

### mangle

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `props` | `ManglePropsConfig` | `undefined` | Mangle property names matching `regex`. |
| `reserved` | `string[]` | `[]` | Names that are never mangled and that mangled names never take. |

`ManglePropsConfig`:

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `regex` | `string` | required | Mangle only the names that this regular expression matches. Uses Rust `regex` crate syntax without slashes or flags, such as `^_`. An empty pattern mangles nothing; a pattern that does not compile returns an error diagnostic. |
| `excludeRegex` | `string` | `undefined` | Exclude property names matching this regular expression (Rust `regex` syntax, such as `^__`), even when they also match `regex`. |
| `reserved` | `string[]` | `[]` | Property names that are never mangled and never generated. |
| `mangleQuoted` | `boolean` | `false` | Also mangle quoted property keys and string keys (e.g. `a["b"]`, `{ "b": 1 }`, `"b" in a`). |

## JsOutput

`minifySync` returns the same [`JsOutput`](/api/javascript/transformer#jsoutput) shape as `transformSync`.

| Field | Contents |
| --- | --- |
| `code` | Minified JavaScript. |
| `map` | Source Map v3 object when `sourceMap` is `true`; absent otherwise. |
