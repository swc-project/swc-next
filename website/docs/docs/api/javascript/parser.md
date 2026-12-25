---
title: Parser
description: parseSync inputs, parser options, results, and diagnostics.
---

# Parser

`parseSync` parses JavaScript, TypeScript, and JSX into an ESTree-based program. It is exported by `@swc-next/core`, `@swc-next/parser`, and their WebAssembly packages `@swc-next/core-wasm` and `@swc-next/parser-wasm`.

## Signature

```ts
declare function parseSync(
  source: string,
  options: ParseApiOptions & { semantic: true },
): SemanticParseResult;
declare function parseSync(
  source: string,
  options?: (ParseApiOptions & { semantic?: false }) | null,
): ParseResult;
declare function parseSync(
  source: string,
  options?: ParseApiOptions | null,
): ParseResult & { readonly semantic?: Semantic };
```

`source` is the complete source text. Omitting `options` or passing `null` uses the defaults below. Parsing is synchronous. By default, error diagnostics throw a `DiagnosticError` (`SyntaxError` with `diagnostics` attached); enable `errorRecovery` to return diagnostics and a recovered AST.

## ParseApiOptions

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`lang`](#lang) | `"js" \| "ts" \| "jsx" \| "tsx" \| "dts" \| "mts" \| "cts"` | `"js"` | Select the input syntax. |
| [`sourceType`](#sourcetype) | `"module" \| "script" \| "commonjs" \| "unambiguous"` | `"module"` | Select module, script, or CommonJS parsing rules, or detect them from the source. |
| [`preserveParens`](#preserveparens) | `boolean` | `true` | Keep explicit nodes for parenthesized expressions and types. |
| [`comments`](#comments) | `"all" \| "none"` | `"all"` | Collect comments in a separate list, or skip collection. |
| [`errorRecovery`](#errorrecovery) | `boolean` | `false` | Return diagnostics and a recovered AST instead of throwing a `DiagnosticError`. |
| [`semanticErrors`](#semanticerrors) | `boolean` | `false` | Also check semantic early errors that require an AST pass. |
| [`semantic`](#semantic) | `boolean` | `false` | Attach a read-only `semantic` snapshot (`scopes`, `bindings`, `references`) to the result. |

Omitted fields use their defaults. Invalid option values, such as `lang: "javascript"` or `preserveParens: 1`, throw a `TypeError`.

### lang

Type: `"js" | "ts" | "jsx" | "tsx" | "dts" | "mts" | "cts"`

Default: `"js"`

Choose the syntax accepted by the parser:

| Value | Syntax |
| --- | --- |
| `"js"` | JavaScript without JSX or TypeScript. |
| `"ts"` | TypeScript without JSX. |
| `"mts"`, `"cts"` | TypeScript without JSX for `.mts` and `.cts` files. |
| `"jsx"` | JavaScript with JSX. |
| `"tsx"` | TypeScript with JSX. |
| `"dts"` | TypeScript declaration files, including `app.d.css.ts`, using ambient declaration rules. |

```js
import { parseSync } from "@swc-next/core";

const typed = parseSync("const answer: number = 42;", { lang: "ts" });
const element = parseSync("const view = <div />;", { lang: "jsx" });
const declarations = parseSync("export const answer: number;", { lang: "dts" });
```

TypeScript annotations and JSX remain in the AST. Selecting a language does not strip types, transform JSX, or type-check the source. Set `sourceType` separately, including for `"mts"` and `"cts"`. For file-based input, use [`langFromPath` and `sourceTypeFromPath`](#path-helpers) together.

### sourceType

Type: `"module" | "script" | "commonjs" | "unambiguous"`

Default: `"module"`

Choose the rules for the file's top level:

| Value | Behavior |
| --- | --- |
| `"module"` | Parse an ES module with strict mode, static `import` / `export`, `import.meta`, and top-level `await`. |
| `"script"` | Parse a classic script. Strict mode applies when enabled by a `"use strict"` directive; static imports and exports are not allowed. |
| `"commonjs"` | Parse with CommonJS wrapper rules, allowing top-level `return` and `new.target`. Strict mode is not enabled automatically. |
| `"unambiguous"` | Detect module syntax first, then CommonJS wrapper syntax, and otherwise use script rules. The resolved value is returned in `program.sourceType`. |

Detection is based on syntax, rather than calls to `require` or assignments to `module.exports`. A dynamic `import()` alone also does not select module mode.

```js
import { parseSync } from "@swc-next/core";

parseSync("return 42;", { sourceType: "commonjs" }).diagnostics;
// []

parseSync("export const answer = 42;", { sourceType: "unambiguous" }).program.sourceType;
// "module"

parseSync("return 42;", { sourceType: "unambiguous" }).program.sourceType;
// "commonjs"

parseSync("const answer = 42;", { sourceType: "unambiguous" }).program.sourceType;
// "script"
```

This option controls parsing only; it does not convert a module to CommonJS or resolve imports. Use [`sourceTypeFromPath`](#path-helpers) when a file extension specifies the source type.

### preserveParens

Type: `boolean`

Default: `true`

Keep parentheses as `ParenthesizedExpression` nodes and, for TypeScript types, `TSParenthesizedType` nodes. With `false`, keep only the inner expression or type, matching typescript-eslint's representation.

```js
import { parseSync } from "@swc-next/core";

const preserved = parseSync("(answer);", { preserveParens: true });
preserved.program.body[0].expression.type;
// "ParenthesizedExpression"
preserved.program.body[0].expression.expression.type;
// "Identifier"

const unwrapped = parseSync("(answer);", { preserveParens: false });
unwrapped.program.body[0].expression.type;
// "Identifier"
```

This changes the tree's shape, not expression precedence. The generator inserts parentheses required to preserve the AST's meaning even when explicit parenthesized nodes were omitted.

### comments

Type: `"all" | "none"`

Default: `"all"`

With `"all"`, return every collected comment in source order in `result.comments`. With `"none"`, skip collection and return an empty array. Comments are separate from the program and are not attached to AST nodes.

```js
import { parseSync } from "@swc-next/core";

const source = "// header\nanswer; /* tail */";
parseSync(source, { comments: "all" }).comments;
// [
//   { type: "Line", value: " header", start: 0, end: 9 },
//   { type: "Block", value: " tail ", start: 18, end: 28 },
// ]

parseSync(source, { comments: "none" }).comments;
// []
```

`value` excludes the comment delimiters, while `start` and `end` include them. Offsets use UTF-16 code units and the end is exclusive. A hashbang such as `#!/usr/bin/env node` is stored separately in `program.hashbang`.

Collecting comments does not make [`generateSync`](/api/javascript/generator) emit them: its JavaScript interface takes the program and formatting options, without the flat comment list.

### errorRecovery

Type: `boolean`

Default: `false`

When parsing produces error diagnostics, the default behavior throws a `DiagnosticError` (`SyntaxError` with all diagnostics attached on `error.diagnostics`). Set `errorRecovery: true` to return the AST and diagnostics instead. The AST may be incomplete for invalid input. This also applies to semantic diagnostics when `semanticErrors` is enabled.

### semanticErrors

Type: `boolean`

Default: `false`

Run an additional AST pass and append semantic early errors to `result.diagnostics`. These include conflicting declarations in the same scope and exports of undeclared local names. Syntax diagnostics are reported regardless of this setting, and semantic checks also run on a recovered AST after syntax errors.

```js
import { parseSync } from "@swc-next/core";

const source = "let answer; let answer;";
parseSync(source, { semanticErrors: false }).diagnostics.length;
// 0

parseSync(source, { semanticErrors: true, errorRecovery: true }).diagnostics.length;
// 1
```

Enabling this option adds diagnostics without changing the AST. Use [`semantic`](#semantic) to inspect scopes, bindings, and references. 

### semantic

Type: `boolean`

Default: `false`

Analyze scopes, declarations, and identifier references and attach a read-only `semantic` snapshot to the returned result:

```js
import { parseSync } from "@swc-next/core";

const { semantic } = parseSync("const a = 1; console.log(a);", {
  semantic: true,
});

const binding = semantic.rootScope.getOwnBinding("a");
const globals = semantic.references
  .filter((ref) => ref.binding === null)
  .map((ref) => ref.node?.name);
// ["console"]
```

See [Semantic](/api/javascript/semantic) for the returned `Semantic` interface. Combining `semantic: true` with `semanticErrors: true` runs semantic analysis once to produce both diagnostics and the snapshot.

## ParseResult

```ts
interface ParseResult {
  readonly program: Program;
  readonly comments: Comment[];
  readonly diagnostics: Diagnostic[];
}

interface SemanticParseResult extends ParseResult {
  readonly semantic: Semantic;
}
```

| Field | Contents |
| --- | --- |
| `program` | The ESTree-based program. Its nodes can be inspected and edited. |
| `comments` | Flat comments with `type: "Line" \| "Block"`, delimiter-free `value`, `start`, and `end`. Empty when collection is disabled. |
| `diagnostics` | Syntax diagnostics and, with `semanticErrors`, semantic early errors. Check these before using recovered output. |
| `semantic` | Present when `semantic: true`. Read-only snapshot of scopes, bindings, and references. |

The program and comments are decoded lazily when accessed. Diagnostics are decoded lazily when `errorRecovery` is enabled. See [AST types](/api/javascript/types) for node declarations.

## Diagnostics and positions

A `Diagnostic` contains:

| Field | Type | Meaning |
| --- | --- | --- |
| `message` | `string` | Description of the issue. |
| `severity` | `"error" \| "warning" \| "hint" \| "info"` | Severity of the diagnostic. |
| `start`, `end` | `number` | UTF-16 offsets in the input source. |
| `help` | `string`, optional | Additional guidance. |
| `labels` | `DiagnosticLabel[]` | Related spans, each with a `message`, `start`, and `end`. |

AST nodes and comments also use UTF-16 offsets. End offsets are exclusive, so `source.slice(start, end)` selects the corresponding span.

## Path helpers

```ts
declare function langFromPath(path: string): Lang;
declare function sourceTypeFromPath(path: string): SourceType;
```

These helpers are exported alongside `parseSync`; they do not read the file. Pass the returned values as parser options:

```js
import { langFromPath, parseSync, sourceTypeFromPath } from "@swc-next/core";

const path = "input.ts";
const { program } = parseSync("const answer: number = 42;", {
  lang: langFromPath(path),
  sourceType: sourceTypeFromPath(path),
});
```

Language and source type options accept strings; their TypeScript names are not runtime enums.

`langFromPath` checks the following suffixes in order:

| Path suffix | Language |
| --- | --- |
| `.d.ts`, `.d.mts`, `.d.cts`, `.d.<extension>.ts` | `"dts"` |
| `.tsx` | `"tsx"` |
| `.mts` | `"mts"` |
| `.cts` | `"cts"` |
| `.ts` | `"ts"` |
| `.jsx` | `"jsx"` |
| Any other suffix | `"js"` |

`sourceTypeFromPath` returns `"module"` for `.mjs` and `.mts`, `"commonjs"` for `.cjs` and `.cts`, and `"unambiguous"` for all other paths. Both helpers use case-sensitive suffix matching and do not inspect `package.json`.
