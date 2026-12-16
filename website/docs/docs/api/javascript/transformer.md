---
title: Transformer
description: transformSync inputs, transform options, source maps, and diagnostics.
---

# Transformer

`transformSync` parses, transforms, and prints JavaScript and TypeScript source in a single call. It is exported by `@swc-next/core`, `@swc-next/transformer`, and their WebAssembly packages `@swc-next/core-wasm` and `@swc-next/transformer-wasm`.

## Signature

```ts
declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;
```

`source` is the complete source text. Omitting `options` or passing `null` uses the defaults below. Transformation is synchronous.

Unlike [`parseSync`](/api/javascript/parser), `transformSync` does not throw on syntax, semantic, configuration, or transform diagnostics; they are returned in `output.diagnostics`. Invalid option types or unknown option fields throw a `TypeError`.

Options encoding is not reentrant. Option getters and `Proxy` traps must not call `transformSync` again while it is encoding options.

## TransformApiOptions

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`filename`](#filename) | `string` | `undefined` | Infer language and source type, and identify the file in diagnostics, transforms, and source maps. |
| [`sourceMap`](#sourcemap) | `boolean` | `false` | Emit a Source Map v3 object in `output.map`. |
| [`inputSourceMap`](#inputsourcemap) | `string` | `undefined` | Compose the generated source map with the Source Map v3 JSON of the input. |
| [`comments`](#comments) | `"all" \| "none"` | `"all"` | Preserve or strip comments in the generated output. |
| [`parser`](#parser) | [`ParserConfig`](/api/javascript/parser#parseapioptions) | `{}` | Override parser language, source type, comments, parentheses, or semantic checks. |
| [`transformer`](#transformer) | [`TransformerConfig`](#transformerconfig) | `{}` | Configure syntax lowering, TypeScript, JSX, decorators, modules, features, assumptions, and polyfills. |
| [`generator`](#generator) | [`GeneratorConfig`](/api/javascript/generator#generateapioptions) | `{}` | Configure code generation formatting (`asciiOnly`, `inlineScript`, `minify`). |
| [`plugins`](#plugins) | `readonly JsPlugin[]` | `undefined` | Run synchronous JavaScript AST plugins. |

### filename

Type: `string`

Used across the pipeline:

- Infers `parser.lang` with [`langFromPath`](/api/javascript/parser#path-helpers) when `parser.lang` is omitted.
- Infers `parser.sourceType` with [`sourceTypeFromPath`](/api/javascript/parser#path-helpers) when `parser.sourceType` is omitted.
- Sets the `sources` entry in the generated source map when `sourceMap` is `true` (defaults to `"input.js"` when `filename` is omitted). With [`inputSourceMap`](#inputsourcemap), `sources` come from the input source map.
- Supplies the source filename to transforms such as JSX development metadata unless overridden by [`transformer.filename`](#transformer-filename).

```js
import { transformSync } from "@swc-next/core";

const output = transformSync(
  "export const App = (props: { name: string }) => <div>{props.name}</div>;",
  { filename: "App.tsx" },
);
```

### sourceMap

Type: `boolean`

Default: `false`

When `true`, `output.map` contains a Source Map v3 object. When `false`, `output.map` is omitted.

```js
import { transformSync } from "@swc-next/core";

const { code, map } = transformSync("const answer: number = 42;", {
  filename: "answer.ts",
  sourceMap: true,
});
```

### inputSourceMap

Type: `string`

The Source Map v3 JSON of the input source, for example from an earlier compilation step. When `sourceMap` is `true`, `output.map` is composed with this map and points to its original sources: `sources`, `sourcesContent`, `ignoreList`, and the original names come from the input source map. Index maps with `sections` are supported. Generated code whose input position has no mapping in the input source map has no mapping in `output.map`.

When the value is not a valid Source Map v3 object, `output.diagnostics` contains a warning and `output.map` points to the input source.

```js
import { transformSync } from "@swc-next/core";

const compiled = transformSync("export const answer: number = 42;", {
  filename: "answer.ts",
  sourceMap: true,
});
const { map } = transformSync(compiled.code, {
  sourceMap: true,
  inputSourceMap: JSON.stringify(compiled.map),
  transformer: { target: "es2015" },
});
// map.sources: ["answer.ts"]
```

### comments

Type: `"all" | "none"`

Default: `"all"`

Controls whether comments are emitted in the generated output. When `parser.comments` is omitted, this option also sets the parser comment mode, except when JSX, TypeScript-with-JSX, or AMD transforms are active: in those cases the parser still collects comments internally so directive pragmas can be read, while `comments: "none"` still strips comments from the output.

### parser

Type: `ParserConfig`

Accepts the same fields as [`ParseApiOptions`](/api/javascript/parser#parseapioptions) except `errorRecovery`: `lang`, `sourceType`, `preserveParens`, `comments`, and `semanticErrors`.

Explicit `parser.lang` and `parser.sourceType` values take precedence over values inferred from `filename`. When `parser.semanticErrors` is `true`, semantic early errors are appended to `output.diagnostics`; if any error diagnostics are reported during parsing or semantic checks, transformation and code generation are skipped.

### transformer

Type: [`TransformerConfig`](#transformerconfig)

Configures syntax transforms. When omitted, TypeScript and JSX transforms are still enabled automatically based on the resolved `lang`.

### generator

Type: [`GeneratorConfig`](/api/javascript/generator#generateapioptions)

Accepts `asciiOnly`, `inlineScript`, and `minify`.

### plugins

Type: `readonly JsPlugin[]`

Runs synchronous AST visitors before or after SWC's built-in transforms.

```ts
interface JsPlugin {
  name: string;
  stage?: "afterParse" | "beforeCodegen";
  visitor: WalkHooks<unknown, Node>;
}
```

| Field | Type | Default | Behavior |
| --- | --- | --- | --- |
| `name` | `string` | Required | Identifier for the plugin. |
| `stage` | `"afterParse" \| "beforeCodegen"` | `"afterParse"` | `"afterParse"` runs before built-in transforms (such as TypeScript erasure and JSX lowering); `"beforeCodegen"` runs after them, just before printing. |
| `visitor` | [`WalkHooks<unknown, Node>`](/api/javascript/walk#hooks) | Required | Synchronous AST visitor hooks. |

```js
import { transformSync } from "@swc-next/core";

transformSync("const answer: number = 42; debugger;", {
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
```

- **Traversal**: Plugins in the same stage share one traversal in array order, so later plugins see earlier edits. Hook signatures and traversal controls (`skip`, `replace`, `remove`, `stop`) follow [`walk`](/api/javascript/walk).
- **Errors**: When plugins are active, syntax, semantic (checked before and after `afterParse` when `parser.semanticErrors` is enabled), and built-in transform errors throw a `SyntaxError` instead of being returned in `output.diagnostics`.
- **Source maps and comments**: Moved nodes map back to their original source locations when `sourceMap: true`. Existing comments stay at their original source positions and do not move with edited nodes.

## TransformerConfig

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`filename`](#transformer-filename) | `string` | Shared `filename` | Override the filename used by transforms, including JSX development metadata. |
| [`target`](#target) | `string \| string[] \| Record<Engine, string>` | None | Target environment for ECMAScript lowering. |
| [`typescript`](#typescript) | `boolean \| TypeScriptConfig` | Enabled for `"ts"`, `"tsx"`, `"dts"` | Strip and lower TypeScript syntax. |
| [`jsx`](#jsx) | `boolean \| JsxConfig` | Enabled for `"jsx"`, `"tsx"` | Transform JSX syntax. |
| [`decorators`](#decorators) | `boolean \| DecoratorConfig` | `false` | Transform decorator syntax. |
| [`module`](#module) | `ModuleConfig` | `"preserve"` | Convert ES modules to another module format or preserve them. |
| [`features`](#features) | `Partial<Record<Feature, boolean>>` | `{}` | Enable or disable individual syntax transforms. |
| [`assumptions`](#assumptions) | `Assumptions` | All `false` | Enable Babel-compatible assumptions for smaller or faster output. |
| [`polyfill`](#polyfill) | `false \| PolyfillConfig` | `false` | Inject `core-js@3` polyfills for the target environment. |

### filename {#transformer-filename}

Type: `string`

Overrides the top-level `filename` for transforms (such as JSX development `__source` metadata) without changing language inference or source map paths.

### target

Type: `"es2015" | ... | "es2026" | "esnext" | (string & {}) | string[] | Partial<Record<Engine, string>>`

Selects the target environment for ECMAScript lowering:

- **ES edition**: `"es2015"` through `"es2026"`, or `"esnext"`.
- **Browserslist query or query list**: a single query string such as `"> 0.5%, not dead"` or an array of queries such as `["chrome 70", "chrome 120"]`.
- **Engine version map**: minimum versions keyed by engine name (`"chrome"`, `"edge"`, `"firefox"`, `"safari"`, `"ios"`, `"opera"`, `"samsung"`, `"node"`, `"deno"`, `"electron"`, `"ie"`, `"android"`, `"opera_mobile"`, `"op_mini"`, `"bb"`, `"baidu"`, `"kaios"`, `"and_qq"`, `"and_uc"`).

```js
import { transformSync } from "@swc-next/core";

transformSync("const x = a ?? b;", { transformer: { target: "es2019" } });
transformSync("const x = a ?? b;", { transformer: { target: { node: "12" } } });
transformSync("const x = a?.b;", { transformer: { target: ["chrome 70", "chrome 120"] } });
```

`target` currently lowers ES2016–ES2022 and supported RegExp syntax. ES2015 and older syntax is not lowered, and `"es3"` / `"es5"` or invalid Browserslist queries return an error diagnostic in `output.diagnostics`.

### typescript

Type: `boolean | TypeScriptConfig`

Default: enabled when the resolved `lang` is `"ts"`, `"tsx"`, or `"dts"`. Pass `false` to keep TypeScript syntax in the output.

```ts
interface TypeScriptConfig {
  verbatimModuleSyntax?: boolean;
  jsxPragma?: string;
  jsxPragmaFrag?: string;
}
```

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `verbatimModuleSyntax` | `boolean` | `false` | Preserve value imports and exports, and disable `const enum` inlining and removal. |
| `jsxPragma` | `string` | `"React.createElement"` | Classic JSX factory whose value import is preserved when JSX syntax is retained. |
| `jsxPragmaFrag` | `string` | `"React.Fragment"` | Classic JSX fragment factory whose value import is preserved when JSX syntax is retained. |

### jsx

Type: `boolean | JsxConfig`

Default: enabled with the `"automatic"` runtime when the resolved `lang` is `"jsx"` or `"tsx"`. Pass `false` to keep JSX syntax in the output.

JSX options target Babel 8; `useSpread` and `useBuiltIns` are not supported.

```ts
interface JsxConfig {
  runtime?: "classic" | "automatic";
  development?: boolean;
  sourceSelf?: boolean;
  importSource?: string;
  pragma?: string;
  pragmaFrag?: string;
  throwIfNamespace?: boolean;
  pure?: boolean;
  displayName?: boolean;
  refresh?: boolean | ReactRefreshConfig;
}

interface ReactRefreshConfig {
  refreshReg?: string;
  refreshSig?: string;
  emitFullSignatures?: boolean;
}
```

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `runtime` | `"classic" \| "automatic"` | `"automatic"` | Choose the JSX runtime transform. |
| `development` | `boolean` | `false` | Emit development helpers (such as `jsxDEV`). |
| `sourceSelf` | `boolean` | `false` | Add `__source` and `__self` props in development mode. |
| `importSource` | `string` | `"react"` | Import source for the automatic runtime. |
| `pragma` | `string` | `"React.createElement"` | Element factory for the classic runtime. |
| `pragmaFrag` | `string` | `"React.Fragment"` | Fragment factory for the classic runtime. |
| `throwIfNamespace` | `boolean` | `true` | Report an error on XML namespace tags (`<ns:tag />`). |
| `pure` | `boolean` | `true` | Annotate generated factory calls as pure. |
| `displayName` | `boolean` | `false` | Add `displayName` to `createReactClass` calls. |
| `refresh` | `boolean \| ReactRefreshConfig` | `false` | Enable React Refresh. Requires `development: true` and ES module source. `true` uses default options (`refreshReg: "$RefreshReg$"`, `refreshSig: "$RefreshSig$"`, `emitFullSignatures: false`). |

### decorators

Type: `boolean | DecoratorConfig`

Default: `false`

Pass `true` to enable `"2023-11"` decorators, or pass a configuration object:

```ts
interface DecoratorConfig {
  version?: "2023-11" | "legacy";
  metadata?: boolean;
}
```

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `version` | `"2023-11" \| "legacy"` | `"2023-11"` | Select the decorator proposal version. |
| `metadata` | `boolean` | `false` | Emit `Reflect.metadata` design-type metadata. Requires `version: "legacy"`; enabling it with `"2023-11"` returns an error diagnostic. |

### module

Type: `ModuleConfig`

Default: `"preserve"`

Selects the module output format. Accepts a format shorthand string or an object discriminated by `type`:

```ts
type ModuleConfig =
  | "preserve"
  | "commonjs"
  | "amd"
  | "umd"
  | "systemjs"
  | ({ type: "preserve" } & PreserveModuleConfig)
  | ({ type: "commonjs" } & CommonJsModuleConfig)
  | ({ type: "amd" } & AmdModuleConfig)
  | ({ type: "umd" } & UmdModuleConfig)
  | ({ type: "systemjs" } & SystemJsModuleConfig);
```

```js
import { transformSync } from "@swc-next/core";

transformSync("export const answer = 42;", {
  transformer: { module: "commonjs" },
});

transformSync('import foo from "foo";\nimport("bar");\nexport const x = foo;', {
  transformer: {
    module: { type: "commonjs", interop: "none", dynamicImport: "preserve" },
  },
});
```

Format-specific options:

| Format | `interop` | `dynamicImport` |
| --- | --- | --- |
| `"preserve"` | — | — |
| `"commonjs"` | `"babel" \| "node" \| "none"` (default `"babel"`) | `"transform" \| "preserve"` (default `"transform"`) |
| `"amd"` | `"babel" \| "node" \| "none"` (default `"babel"`) | `"transform" \| "preserve"` (default `"transform"`) |
| `"umd"` | `"babel" \| "node" \| "none"` (default `"babel"`) | — |
| `"systemjs"` | — | — |

Passing an option unsupported by the chosen `type` (such as `interop` on `"preserve"`) throws a `TypeError`.

- `interop`: interoperability strategy for lowered default and namespace imports (`"babel"`, `"node"`, or `"none"`).
- `dynamicImport`: `"transform"` lowers dynamic `import()` calls for the target module format; `"preserve"` leaves them as `import()`.

### features

Type: `Partial<Record<Feature, boolean>>`

Per-feature overrides applied after `target` resolution. `true` enables a transform; `false` disables it even if `target` would otherwise enable it.

Supported feature names:

| Group | Feature keys |
| --- | --- |
| ES2016 | `"exponentiation-operator"` |
| ES2017 | `"async-to-generator"`, `"async-generator-functions"` |
| ES2018 | `"object-rest-spread"` |
| ES2019 | `"optional-catch-binding"` |
| ES2020 | `"export-namespace-from"`, `"nullish-coalescing-operator"`, `"optional-chaining"` |
| ES2021 | `"logical-assignment-operators"` |
| ES2022 | `"class-static-block"`, `"class-properties"`, `"private-property-in-object"` |
| RegExp | `"dotall-regex"`, `"sticky-regex"`, `"unicode-regex"`, `"unicode-sets-regex"` |

```js
import { transformSync } from "@swc-next/core";

const output = transformSync("a ?? b; a?.b;", {
  transformer: {
    target: "es2019",
    features: { "nullish-coalescing-operator": false },
  },
});
```

### assumptions

Type: `Assumptions`

Babel-compatible assumptions. All fields are optional booleans and default to `false`:

```ts
interface Assumptions {
  constantSuper?: boolean;
  ignoreFunctionLength?: boolean;
  noDocumentAll?: boolean;
  objectRestNoSymbols?: boolean;
  privateFieldsAsProperties?: boolean;
  pureGetters?: boolean;
  setPublicClassFields?: boolean;
  setSpreadProperties?: boolean;
}
```

### polyfill

Type: `false | PolyfillConfig`

Default: `false`

Injects `core-js@3` polyfills based on the target environment. Only `core-js@3` is supported (`core-js@2` and `regenerator-runtime` are not supported).

```ts
interface PolyfillConfig {
  mode: "entry-global" | "usage-global";
  coreJs: string;
  target?: string | string[] | Partial<Record<Engine, string>>;
  proposals?: boolean;
  modules?: Record<string, boolean>;
}
```

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| `mode` | `"entry-global" \| "usage-global"` | Required | `"entry-global"` expands manual side-effect `import "core-js/..."` statements for the target environment; `"usage-global"` injects `core-js/modules/*.js` imports based on detected API usage. |
| `coreJs` | `string` | Required | Installed `core-js` 3.x version (such as `"3.38"` or `"3.38.1"`). Passing a non-3.x or invalid version returns an error diagnostic. |
| `target` | `string \| string[] \| Partial<Record<Engine, string>>` | Inherited from `transformer.target` | Browserslist query, query list, or engine version map. ES edition strings (such as `"es2020"`) are not supported for polyfills and return an error diagnostic; when no target is configured at either level, no automatic polyfills are injected (explicit `modules` overrides still apply). |
| `proposals` | `boolean` | `false` | Include shipped ES proposals (`esnext.*`) and enable `es.*` to `esnext.*` version fallback in `"usage-global"` mode. |
| `modules` | `Record<string, boolean>` | `{}` | Per-module overrides: `true` force-includes a `core-js` module and `false` excludes it. Unknown module names return an error diagnostic. |

```js
import { transformSync } from "@swc-next/core";

const output = transformSync("Object.fromEntries([]);", {
  transformer: {
    target: { chrome: "71" },
    polyfill: {
      mode: "usage-global",
      coreJs: "3.38",
    },
  },
});
```

To lower syntax with an ES edition while selecting polyfills by browser versions, specify `polyfill.target` separately:

```js
import { transformSync } from "@swc-next/core";

const output = transformSync("const x = a ?? Object.fromEntries([]);", {
  transformer: {
    target: "es2019",
    polyfill: {
      mode: "usage-global",
      coreJs: "3.38",
      target: ["chrome >= 71"],
      modules: { "es.array.at": true },
    },
  },
});
```

## JsOutput

```ts
interface SourceMap {
  version: number;
  sources: string[];
  sourcesContent: Array<string | null>;
  names: string[];
  mappings: string;
  ignoreList?: number[];
}

interface JsOutput {
  code: string;
  map?: SourceMap;
  diagnostics: Diagnostic[];
}
```

| Field | Contents |
| --- | --- |
| `code` | Transformed JavaScript (or TypeScript/JSX when preserved). Empty string when parsing, semantic checks, or transformer configuration reports an error diagnostic. |
| `map` | Source Map v3 object when `sourceMap` is `true`; absent otherwise. An entry of `sourcesContent` is `null` only when `inputSourceMap` has no content for that source. The TypeScript return type of a call without `inputSourceMap` has `sourcesContent: string[]`; options in a variable typed as the options interface do not get this type, so write them with `satisfies` instead of a type annotation. |
| `diagnostics` | Syntax, semantic (when `parser.semanticErrors` is enabled), configuration, and transform diagnostics. |

See [Diagnostics and positions](/api/javascript/parser#diagnostics-and-positions) for the `Diagnostic` and `DiagnosticLabel` shapes.
