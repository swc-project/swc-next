---
title: Minifier
description: minifySync inputs, compression and mangling options, source maps, and diagnostics.
---

# Minifier

:::warning
The minifier is under active development. Its optimizations, behavior, and options are incomplete and may change.
:::

`minifySync` parses, minifies, and prints JavaScript source in a single call. It is exported by `@swc-next/minifier` and its WebAssembly package `@swc-next/minifier-wasm`.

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

The minifier follows the same assumptions as the [SWC v1 minifier](https://swc.rs/docs/configuration/minification#assumptions):

- **No TDZ errors**: Code never accesses `let`, `const`, or `class` bindings before initialization, so dead code whose only effect would be a TDZ `ReferenceError` can be removed.
- **Pure computed keys**: Converting a computed property key in an object or class to a property key has no side effects and does not throw (do not rely on side-effecting `toString`, `valueOf`, or `Symbol.toPrimitive`), and static class keys are never `"prototype"`.
- **Pure global reads**: Reading a global variable has no side effects (do not define side-effecting getters on `globalThis`).
- **No indirect or external global mutations**: Code does not mutate globals or their properties through `globalThis` (such as `globalThis.x = 1` or `Object.assign(globalThis, ...)`), and external scripts, indirect `eval`, or host calls (such as `scrollY` during scrolling) do not change globals while the program runs.
- **Reordered missing-global errors**: Global reads may move ahead of earlier calls (for example `const v = load(); use(v)` → `use(load())`), so a missing global's `ReferenceError` can happen earlier. Evaluation order is preserved only directly inside a `try { ... } catch` block, except for standard globals assumed present by [`pristineGlobals`](#pristineglobals).

## MinifyApiOptions

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`filename`](#filename) | `string` | `undefined` | Infer `parser.sourceType` when omitted, and set the `sources` entry in source maps. |
| [`sourceMap`](#sourcemap) | `boolean` | `false` | Emit a Source Map v3 object in `output.map`. |
| [`comments`](#comments) | `"all" \| "none"` | `"none"` | Preserve or strip comments in the generated output. |
| [`parser`](#parser) | [`ParserConfig`](/api/javascript/parser#parseapioptions) | `{}` | Override parser source type, language, comments, parentheses, or semantic checks. |
| [`minifier`](#minifierconfig) | [`MinifierConfig`](#minifierconfig) | `{}` | Configure compression and name mangling. |
| [`generator`](#generator) | [`GeneratorConfig`](/api/javascript/generator#generateapioptions) | `{ minify: true }` | Configure code generation formatting. |

### filename

Type: `string`

Infers `parser.sourceType` with [`sourceTypeFromPath`](/api/javascript/parser#path-helpers) when `parser.sourceType` is omitted, and sets the `sources` entry of the generated source map (defaults to `"input.js"`).

```js
import { minifySync } from "@swc-next/minifier";

const { code, map } = minifySync("const x = 1; console.log(x);", {
  filename: "app.mjs",
  sourceMap: true,
});
// Parsed as ES module; map.sources is ["app.mjs"]
```

### sourceMap

Type: `boolean`

Default: `false`

When `true`, `output.map` contains a Source Map v3 object. When `false`, `output.map` is omitted.

```js
import { minifySync } from "@swc-next/minifier";

const { code, map } = minifySync("export const x = 1 + 2;", {
  filename: "math.js",
  sourceMap: true,
});
```

### comments

Type: `"all" | "none"`

Default: `"none"`

Controls whether comments are emitted in the generated output. When `parser.comments` is omitted, `"all"` parses all comments and `"none"` still reads optimizer annotations such as `/*#__PURE__*/`.

```js
import { minifySync } from "@swc-next/minifier";

minifySync("/* banner */\nexport const x = 1;", { comments: "all" }).code;
// /* banner */export const x=1;
```

### parser

Type: `ParserConfig`

Accepts the same fields as [`ParseApiOptions`](/api/javascript/parser#parseapioptions) except `errorRecovery` and `semantic`:

- `sourceType` resolves in order: explicit `parser.sourceType`, [`sourceTypeFromPath`](/api/javascript/parser#path-helpers) on `filename`, then `"unambiguous"`.
- `lang` defaults to `"js"` and is not inferred from `filename`.
- `preserveParens` defaults to `false`.
- `comments` overrides parser comment collection when set; when omitted, `comments: "all"` collects all comments and `comments: "none"` still reads optimizer annotations such as `/*#__PURE__*/`.
- `semanticErrors` defaults to `false`; when `true`, semantic early errors throw a `DiagnosticError` before minification.

```js
import { minifySync } from "@swc-next/minifier";

minifySync("let x; let x;", {
  parser: { sourceType: "script", semanticErrors: true },
});
// Throws DiagnosticError for duplicate declaration
```

### generator

Type: [`GeneratorConfig`](/api/javascript/generator#generateapioptions)

Default: `{ minify: true }`

Configures code generation formatting (`asciiOnly`, `inlineScript`, `minify`). Unlike `generateSync`, `minifySync` defaults `generator.minify` to `true`; pass `generator: { minify: false }` for readable output.

```js
import { minifySync } from "@swc-next/minifier";

minifySync("export const x = 1 + 2;", {
  generator: { minify: false },
}).code;
// export const x = 3;\n
```

## MinifierConfig

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`target`](#target) | `MinifyTarget` | `"es2019"` | Limit the newest syntax compression can introduce. |
| [`define`](#define) | `Record<string, string>` | `{}` | Replace global identifiers, static property chains, and `typeof` expressions before compression and mangling. |
| [`keepClassNames`](#keepclassnames) | `boolean` | `false` | Preserve class names during compression and mangling. |
| [`keepFnNames`](#keepfnnames) | `boolean` | `false` | Preserve function and method names during compression and mangling. |
| [`topLevel`](#toplevel) | `boolean` | `false` | Optimize and mangle top-level bindings in scripts too. |
| [`compress`](#compress) | `boolean \| CompressConfig` | `true` | Enable, disable, or customize AST compression. |
| [`mangle`](#mangle) | `boolean \| MangleConfig` | `true` | Enable, disable, or customize name mangling. |

### target

Type: `MinifyTarget` (`"es5" | "es2015" | ... | "es2026" | "esnext"`)

Default: `"es2019"`

Limits the newest ECMAScript syntax that compression can introduce. Existing syntax in the input is not lowered.

```js
// Before
export function get(x) {
  return x === null || x === void 0 ? fallback() : x;
}

// After (target: "es2019")
export function get(x) {
  return x == null ? fallback() : x;
}

// After (target: "es2020")
export function get(x) {
  return x ?? fallback();
}
```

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

### keepClassNames

Type: `boolean`

Default: `false`

Preserves class names across compression and mangling so `cls.name` remains unchanged.

```js
// Before
export function create() {
  class Widget {}
  return Widget;
}

// After (keepClassNames: false)
export function create() {
  class e {}
  return e;
}

// After (keepClassNames: true)
export function create() {
  class Widget {}
  return Widget;
}
```

### keepFnNames

Type: `boolean`

Default: `false`

Preserves function and method names across compression and mangling so `fn.name` remains unchanged.

```js
// Before
export function create() {
  function helper() {}
  return helper;
}

// After (keepFnNames: false)
export function create() {
  function e() {}
  return e;
}

// After (keepFnNames: true)
export function create() {
  function helper() {}
  return helper;
}
```

### topLevel

Type: `boolean`

Default: `false`

Optimizes and mangles top-level bindings in scripts as well. Exported names are always preserved, and this behavior is always enabled when parsed as `"module"`.

```js
// Before (sourceType: "script")
let count = 0;
count += 1;
console.log(count);

// After (topLevel: false)
let count = 0;
count += 1, console.log(count);

// After (topLevel: true)
let n = 0;
n += 1, console.log(n);
```

### compress

Type: `boolean | CompressConfig`

Default: `true`

Pass `false` to disable compression, `true` for the default settings, or a [`CompressConfig`](#compressconfig) object to override individual passes.

```js
import { minifySync } from "@swc-next/minifier";

minifySync("export const x = 1 + 2;", {
  minifier: { compress: false },
}).code;
// export const x=1+2;
```

### mangle

Type: `boolean | MangleConfig`

Default: `true`

Pass `false` to disable name mangling, `true` for the default settings, or a [`MangleConfig`](#mangleconfig) object to customize identifier and property mangling.

```js
import { minifySync } from "@swc-next/minifier";

minifySync("export function add(first, second) { return first + second; }", {
  minifier: { mangle: false },
}).code;
// export function add(first,second){return first+second}
```

## CompressConfig

All boolean compression options default to `true` unless noted. The examples below are formatted for readability and focus on each option's own transformation (default `minifySync` also compacts whitespace and mangles local names).

| Option | Type | Default | Summary |
| --- | --- | --- | --- |
| [`arrows`](#arrows) | `boolean` | `true` | Shorten single-return arrows and convert eligible object methods to arrows. |
| [`blocks`](#blocks) | `boolean` | `true` | Remove empty statements and unnecessary blocks. |
| [`booleans`](#booleans) | `boolean` | `true` | Shorten boolean literals, truthiness contexts, negations, and boolean conditionals. |
| [`collapseVars`](#collapsevars) | `boolean` | `true` | Move single-use local values and assignments into their next read. |
| [`comparisons`](#comparisons) | `boolean` | `true` | Shorten comparisons whose operand types allow it. |
| [`conditionals`](#conditionals) | `boolean` | `true` | Shorten `if` statements and conditional expressions (`?.`/`??` at ES2020, logical assignments at ES2021). |
| [`constToLet`](#consttolet) | `boolean` | `true` | Change never-reassigned local `const` declarations to `let`. |
| [`deadCode`](#deadcode) | `boolean` | `true` | Remove unreachable branches, falsy loops, and statements after jumps. |
| [`directives`](#directives) | `boolean` | `true` | Remove redundant `"use strict"` directives. |
| [`dropConsole`](#dropconsole) | `boolean` | `false` | Replace global `console.*` calls with `void 0` without evaluating arguments. |
| [`dropDebugger`](#dropdebugger) | `boolean` | `true` | Remove `debugger` statements. |
| [`evaluate`](#evaluate) | `boolean` | `true` | Fold constant expressions when the result is shorter. |
| [`globalDefs`](#globaldefs) | `boolean` | `true` | Shorten unshadowed `undefined`, `Infinity`, and `NaN`. |
| [`hoistFuns`](#hoistfuns) | `boolean` | `true` | Move function declarations before preceding statements. |
| [`hoistVars`](#hoistvars) | `boolean` | `false` | Hoist initialized `var` declarations into the first `var` in a function. |
| [`ifReturn`](#ifreturn) | `boolean` | `true` | Shorten conditional returns, tail jumps, and identical `switch` cases. |
| [`iifeParams`](#iifeparams) | `boolean` | `true` | Drop unused or unpassed IIFE parameters and unused pure arguments. |
| [`inline`](#inline) | `boolean` | `true` | Inline single-return functions, void-body IIFEs, and trivial wrappers. |
| [`joinVars`](#joinvars) | `boolean` | `true` | Join adjacent declarations and merge following property assignments into object literals. |
| [`keepFargs`](#keepfargs) | `boolean` | `true` | Keep unused trailing parameters on non-IIFE functions. |
| [`loops`](#loops) | `boolean` | `true` | Shorten `while`, `do-while`, and `for` loops. |
| [`negateIife`](#negateiife) | `boolean` | `true` | Negate IIFEs in statement position to drop outer parentheses. |
| [`pristineGlobals`](#pristineglobals) | `boolean` | `true` | Assume standard globals and prototypes are unmodified. |
| [`properties`](#properties) | `boolean` | `true` | Shorten static string, integer, and constant computed property keys. |
| [`pureFuncs`](#purefuncs) | `string[]` | `[]` | Treat calls to named functions as side-effect-free when unused. |
| [`reduceFuncs`](#reducefuncs) | `boolean` | `true` | Move single-use local functions to their only reference. |
| [`reduceVars`](#reducevars) | `boolean` | `true` | Inline safe local constants, constant records, and `this` aliases. |
| [`sequences`](#sequences) | `boolean` | `true` | Join adjacent expression statements with comma operators. |
| [`sideEffects`](#sideeffects) | `boolean` | `true` | Remove unused side-effect-free expressions and `/*#__PURE__*/` calls. |
| [`typeofs`](#typeofs) | `boolean` | `true` | Shorten `typeof` comparisons against `"undefined"`. |
| [`unused`](#unused) | `boolean` | `true` | Remove unused local bindings, expression names, `catch` bindings, and write-only variables. |

### arrows

Type: `boolean` | Default: `true`

Shortens single-return arrow functions and converts eligible object methods and IIFEs to arrow functions (at ES2015+).

```js
// Before
const obj = { f(x) { return x + 1; } };
const double = (x) => { return x * 2; };

// After
const obj = { f: (x) => x + 1 };
const double = (x) => x * 2;
```

### blocks

Type: `boolean` | Default: `true`

Removes empty statements, unwraps redundant single-statement blocks, and merges blocks without lexical declarations.

```js
// Before
if (ok) {
  run();
}
;

// After
if (ok) run();
```

### booleans

Type: `boolean` | Default: `true`

Shortens boolean literals (`true` → `!0`, `false` → `!1`), truthiness contexts, negations, and boolean conditionals.

```js
// Before
export const enabled = true;
export function f(a, b) {
  if (!!a) run();
  return a ? false : b;
}

// After
export const enabled = !0;
export function f(a, b) {
  if (a) run();
  return !a && b;
}
```

### collapseVars

Type: `boolean` | Default: `true`

Moves single-use local initializers and assignments forward into their next read when intermediate code cannot observe or mutate them. Respects `/*#__NOINLINE__*/`.

```js
// Before
function f(g) {
  const value = g();
  return value.name;
}

// After
function f(g) {
  return g().name;
}
```

### comparisons

Type: `boolean` | Default: `true`

Shortens comparisons whose operand types permit it. Assumes no value is `document.all`.

```js
// Before
!(a == b);
a === null || a === void 0;
typeof a === "string";

// After
a != b;
a == null;
"string" == typeof a;
```

### conditionals

Type: `boolean` | Default: `true`

Shortens `if` statements and conditional expressions. Restores optional chaining (`?.`) and nullish coalescing (`??`) at ES2020+, and logical assignments (`||=`, `&&=`, `??=`) at ES2021+.

```js
// Before
function f(ok, cond, a, b) {
  if (ok) run();
  if (cond) return a; else return b;
}

// After
function f(ok, cond, a, b) {
  ok && run();
  return cond ? a : b;
}
```

### constToLet

Type: `boolean` | Default: `true`

Changes never-reassigned local `const` declarations to `let` at ES2015+ so they are shorter and can merge with adjacent `let` declarations. Exports, top-level script bindings, and `eval`/`with` scopes are kept.

```js
// Before
function f() {
  const a = x();
  let b = y();
  return a + b;
}

// After
function f() {
  let a = x(), b = y();
  return a + b;
}
```

### deadCode

Type: `boolean` | Default: `true`

Removes unreachable branches, falsy-condition loops, and statements after jumps while preserving condition side effects and hoisted `var` names.

```js
// Before
function f() {
  if (check() && false) unused();
  return 1;
  unreachable();
}

// After
function f() {
  check();
  return 1;
}
```

### directives

Type: `boolean` | Default: `true`

Removes redundant `"use strict"` directives in scopes that are already strict (such as ES modules or nested functions).

```js
// Before (ES module)
"use strict";
export const x = 1;

// After
export const x = 1;
```

### dropConsole

Type: `boolean` | Default: `false`

Replaces calls to unshadowed global `console` methods with `void 0` (or removes them in statement position), without evaluating their arguments.

```js
// Before
console.log(debugInfo());
const v = console.warn("slow");

// After (dropConsole: true)
const v = void 0;
```

### dropDebugger

Type: `boolean` | Default: `true`

Removes `debugger` statements.

```js
// Before
function f() {
  debugger;
  return 1;
}

// After
function f() {
  return 1;
}
```

### evaluate

Type: `boolean` | Default: `true`

Folds constant expressions (operators, strings, template literals, arrays, `Math`, `Number`, `RegExp`, and compound self-assignments) when the result is shorter.

```js
// Before
export const n = 1 + 2 * 3;
export const s = "hel" + "lo";

// After
export const n = 7;
export const s = "hello";
```

### globalDefs

Type: `boolean` | Default: `true`

Shortens unshadowed global constants `undefined`, `Infinity`, and `NaN`.

```js
// Before
export const a = undefined;
export const b = Infinity;

// After
export const a = void 0;
export const b = 1 / 0;
```

### hoistFuns

Type: `boolean` | Default: `true`

Moves function declarations before preceding statements so neighboring statements can be combined.

```js
// Before
function f() {
  a();
  function helper() {}
  b();
  return helper;
}

// After
function f() {
  function helper() {}
  return a(), b(), helper;
}
```

### hoistVars

Type: `boolean` | Default: `false`

Hoists initialized `var` declarations into the first `var` in a function and leaves assignments in place. Disabled by default because it often increases gzip size.

```js
// Before
function f() {
  var a = x();
  run();
  var b = y();
  return a + b;
}

// After (hoistVars: true)
function f() {
  var a = x(), b;
  return run(), b = y(), a + b;
}
```

### ifReturn

Type: `boolean` | Default: `true`

Shortens conditional returns, removes redundant trailing `return;`, `continue;`, and `break;`, simplifies `return void 0` to `return`, and merges adjacent identical `switch` cases.

```js
// Before
function f(a) {
  if (a) return;
  work();
  return;
}

// After
function f(a) {
  a || work();
}
```

### iifeParams

Type: `boolean` | Default: `true`

Drops unused or unpassed parameters (including unused middle parameters) from immediately invoked function expressions and removes unused pure call arguments.

```js
// Before
(function (a, unused, undef) {
  log(a);
  return a === undef;
})(x);

// After
(function (a) {
  log(a);
  return a === void 0;
})(x);
```

### inline

Type: `boolean` | Default: `true`

Inlines calls to single-return functions, void-body IIFEs, and trivial wrapper functions. Respects `/*#__NOINLINE__*/`.

```js
// Before
(function (a) {
  return a.b;
})(obj);

// After
obj.b;
```

### joinVars

Type: `boolean` | Default: `true`

Joins adjacent declarations of the same kind, moves `var` into a following `for` initializer, hoists uninitialized `var` names, and (with `sequences` and `pristineGlobals`) merges following property assignments into an object literal initializer.

```js
// Before
function f() {
  var a = x();
  var b = y();
  var o = {};
  o.k = 1;
  return [a, b, o];
}

// After
function f() {
  var a = x(), b = y(), o = { k: 1 };
  return [a, b, o];
}
```

### keepFargs

Type: `boolean` | Default: `true`

Keeps unused trailing parameters on functions that are not called immediately (preserving `fn.length`). Set to `false` to drop unused trailing parameters on functions that do not read `arguments`.

```js
// Before
export function f(a, unused) {
  return a;
}

// After (keepFargs: false)
export function f(a) {
  return a;
}
```

### loops

Type: `boolean` | Default: `true`

Shortens `while`, `do-while`, and `for` loops (such as `while (true)` → `for (;;)`, folding a leading `if (cond) break;` into the test, and unwrapping `do ... while (false)`).

```js
// Before
while (true) {
  if (done) break;
  step();
}

// After
for (; !done; ) step();
```

### negateIife

Type: `boolean` | Default: `true`

Negates immediately invoked function expressions in statement position to avoid wrapping parentheses.

```js
// Before
(function () {
  this.init();
})();

// After
!function () {
  this.init();
}();
```

### pristineGlobals

Type: `boolean` | Default: `true`

Assumes standard global constructors, built-in namespaces (`Math`, `Object`, `console`, etc.), and built-in prototypes are unmodified. Enables simplifying builtin calls, dropping redundant `new`, removing unused empty `Map`/`Set`/`WeakMap`/`WeakSet` (at ES2015+) and `Object.keys` on literals, and reordering values past builtin or `console` method reads.

```js
// Before
const list = new Array(0);
const flag = Boolean(x);
throw new Error("fail");

// After
const list = [];
const flag = !!x;
throw Error("fail");
```

### properties

Type: `boolean` | Default: `true`

Shortens static string, canonical integer, and constant computed property keys.

```js
// Before
obj["foo"];
obj["404"];
const x = { "bar": 1, ["baz"]: 2 };

// After
obj.foo;
obj[404];
const x = { bar: 1, baz: 2 };
```

### pureFuncs

Type: `string[]` | Default: `[]`

Function names (matched by spelling, such as `"Math.floor"` or `"invariant"`) whose unused calls are removed, keeping only their arguments' side effects.

```js
// Before
invariant(check(), "bad state");

// After (pureFuncs: ["invariant"])
check();
```

### reduceFuncs

Type: `boolean` | Default: `true`

Moves single-use local functions directly to their only reference. Respects `/*#__NOINLINE__*/`.

```js
// Before
function run(x) {
  function step(a) {
    sideEffect(a);
    return a + 1;
  }
  return step(x);
}

// After
function run(x) {
  return ((a) => {
    sideEffect(a);
    return a + 1;
  })(x);
}
```

### reduceVars

Type: `boolean` | Default: `true`

Inlines never-reassigned local constants, non-escaping constant object literals, and `this` aliases (`var self = this`) when shorter. Reads of top-level and exported `const` bindings are also inlined while their declarations stay.

```js
// Before
function f(x) {
  const offset = 1;
  const self = this;
  return self.value + x + offset;
}

// After
function f(x) {
  return this.value + x + 1;
}
```

### sequences

Type: `boolean` | Default: `true`

Joins adjacent expression statements with the comma operator and folds them into leading expressions of following statements.

```js
// Before
function f() {
  a();
  b();
  return c();
}

// After
function f() {
  return a(), b(), c();
}
```

### sideEffects

Type: `boolean` | Default: `true`

Removes unused side-effect-free expressions and `/*#__PURE__*/` calls while keeping argument side effects.

```js
// Before
1 + 2;
/*#__PURE__*/ wrap(effect());

// After
effect();
```

### typeofs

Type: `boolean` | Default: `true`

Shortens `typeof` comparisons with `"undefined"`.

```js
// Before
typeof a === "undefined";
typeof a !== "undefined";

// After
"u" < typeof a;
"u" > typeof a;
```

### unused

Type: `boolean` | Default: `true`

Removes unused local declarations, unused function and class expression names, unused `catch` bindings (at ES2019+), and write-only `var`/`let` bindings while preserving initializer and assignment side effects.

```js
// Before
function f() {
  let unused = sideEffect();
  unused = 1;
  return 0;
}

// After
function f() {
  sideEffect();
  return 0;
}
```

## MangleConfig

Mangling shortens local bindings and class private names (such as `#value` → `#a`), while keeping bindings visible to `eval` or `with`.

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`reserved`](#reserved) | `string[]` | `[]` | Names that are never mangled and that mangled names never take. |
| [`props`](#props) | `ManglePropsConfig` | `undefined` | Opt-in regex-whitelisted property name mangling. |

### reserved

Type: `string[]`

Default: `[]`

Identifier names that are never renamed and never generated as mangled names.

```js
// Before
export function run(keepMe, renameMe) {
  return keepMe + renameMe;
}

// After (reserved: ["keepMe"])
export function run(keepMe, e) {
  return keepMe + e;
}
```

### props

Type: `ManglePropsConfig`

Default: `undefined` (disabled)

Renames statically referenced property keys matching `regex`. Built-in special names (`constructor`, `__proto__`), numeric strings, and `reserved` names are always kept. Computed keys like `obj[k]` are not renamed.

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`regex`](#regex) | `string` | Required | Rust `regex-lite` pattern selecting property names to mangle. |
| [`excludeRegex`](#excluderegex) | `string` | `undefined` | Rust `regex-lite` pattern excluding matching property names even if they match `regex`. |
| [`reserved`](#props-reserved) | `string[]` | `[]` | Property names that are never mangled and never generated. |
| [`mangleQuoted`](#manglequoted) | `boolean` | `false` | Also mangle quoted property keys and string keys. |

#### regex

Type: `string` (required)

Mangles only property names matching this regular expression. Uses Rust [`regex-lite`](https://docs.rs/regex-lite) crate syntax without slashes or flags (write `^_`, not `/^_/`). `\w`, `\d`, `\s`, `\b`, and `(?i)` are ASCII-only, and Unicode classes such as `\p{L}` are invalid. An empty pattern mangles nothing; an invalid pattern throws a `DiagnosticError`.

```js
// Before
export const user = { _firstName: "Ada", publicName: "Ada" };
console.log(user._firstName, user.publicName);

// After (regex: "^_")
export const user = { a: "Ada", publicName: "Ada" };
console.log(user.a, user.publicName);
```

#### excludeRegex

Type: `string`

Excludes property names matching this Rust `regex-lite` pattern even when they also match `regex`. An invalid pattern throws a `DiagnosticError`.

```js
// Before
export const user = { _internal: 1, __meta: 2 };

// After (regex: "^_", excludeRegex: "^__")
export const user = { a: 1, __meta: 2 };
```

#### reserved {#props-reserved}

Type: `string[]`

Default: `[]`

Property names that are never mangled and never generated as mangled property names.

```js
// Before
export const user = { _secret: 1, _keep: 2 };

// After (regex: "^_", reserved: ["_keep"])
export const user = { a: 1, _keep: 2 };
```

#### mangleQuoted

Type: `boolean`

Default: `false`

Also mangles quoted property keys and string keys (such as `a["b"]`, `{ "b": 1 }`, and `"b" in a`).

```js
// Before
export const obj = { "_key": 1 };
console.log(obj["_key"], "_key" in obj);

// After (regex: "^_", mangleQuoted: true)
export const obj = { a: 1 };
console.log(obj.a, "a" in obj);
```

## JsOutput

`minifySync` returns the same [`JsOutput`](/api/javascript/transformer#jsoutput) shape as `transformSync`.

| Field | Contents |
| --- | --- |
| `code` | Minified JavaScript. |
| `map` | Source Map v3 object when `sourceMap` is `true`; absent otherwise. |
