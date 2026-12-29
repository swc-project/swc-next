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

Syntax, semantic, configuration, and transform errors throw a `DiagnosticError` (`SyntaxError` with `diagnostics` attached). Invalid option types or unknown option fields throw a `TypeError`.

Options encoding is not reentrant. Option getters and `Proxy` traps must not call `transformSync` again while it is encoding options.

## TransformApiOptions

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`filename`](#filename) | `string` | `undefined` | Infer language and source type, and identify the file in diagnostics, transforms, and source maps. |
| [`sourceMap`](#sourcemap) | `boolean` | `false` | Emit a Source Map v3 object in `output.map`. |
| [`comments`](#comments) | `"all" \| "none"` | `"all"` | Preserve or strip comments in the generated output. |
| [`parser`](#parser) | [`ParserConfig`](/api/javascript/parser#parseapioptions) | `{}` | Override parser language, source type, comments, parentheses, or semantic checks. |
| [`transformer`](#transformer) | [`TransformerConfig`](#transformerconfig) | `{}` | Configure syntax lowering, TypeScript, JSX, decorators, modules, features, assumptions, and polyfills. |
| [`generator`](#generator) | [`GeneratorConfig`](/api/javascript/generator#generateapioptions) | `{}` | Configure code generation formatting (`asciiOnly`, `inlineScript`, `minify`). |
| [`plugins`](#plugins) | `readonly JsPlugin[]` | `undefined` | Run JavaScript visitors and loaded Wasm plugins. |

### filename

Type: `string`

Used across the pipeline:

- Infers `parser.lang` with [`langFromPath`](/api/javascript/parser#path-helpers) when `parser.lang` is omitted.
- Infers `parser.sourceType` with [`sourceTypeFromPath`](/api/javascript/parser#path-helpers) when `parser.sourceType` is omitted.
- Sets the `sources` entry in the generated source map when `sourceMap` is `true` (defaults to `"input.js"` when `filename` is omitted).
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

### comments

Type: `"all" | "none"`

Default: `"all"`

Controls whether comments are emitted in the generated output. When `parser.comments` is omitted, this option also sets the parser comment mode, except when JSX, TypeScript-with-JSX, or AMD transforms are active: in those cases the parser still collects comments internally so directive pragmas can be read, while `comments: "none"` still strips comments from the output.

### parser

Type: `ParserConfig`

Accepts the same fields as [`ParseApiOptions`](/api/javascript/parser#parseapioptions) except `errorRecovery` and `semantic`: `lang`, `sourceType`, `preserveParens`, `comments`, and `semanticErrors`.

Explicit `parser.lang` and `parser.sourceType` values take precedence over values inferred from `filename`. When `parser.semanticErrors` is `true`, semantic early errors are checked as well as parse errors. Either kind of error stops transformation before code generation and throws a `DiagnosticError`.

### transformer

Type: [`TransformerConfig`](#transformerconfig)

Configures syntax transforms. When omitted, TypeScript and JSX transforms are still enabled automatically based on the resolved `lang`.

### generator

Type: [`GeneratorConfig`](/api/javascript/generator#generateapioptions)

Accepts `asciiOnly`, `inlineScript`, and `minify`.

### plugins

Type: `readonly JsPlugin[]`

Runs JavaScript visitors and loaded Wasm plugins synchronously before or after built-in transforms.

```ts
type JsPlugin = PlainJsPlugin | SemanticJsPlugin | LoadedWasmPlugin;

interface WasmPlugin {
  name: string;
  stage?: "afterParse" | "beforeCodegen";
  trusted: boolean;
  semantic?: false;
  source: Uint8Array | ArrayBuffer;
  options?: unknown;
}

declare function loadWasmPlugins(plugins: readonly WasmPlugin[]): Promise<LoadedWasmPlugin[]>;
declare function mergePlugins(plugins: readonly PlainJsPlugin[]): PlainJsPlugin;
```

Set `trusted: true` on each Wasm descriptor to accept its output AST without validating it as untrusted input. Untrusted plugins are not supported. `semantic` defaults to `false`; Wasm plugins do not support `semantic: true`. Pass Wasm plugin bytes (a Node Buffer is also accepted) and JSON-serializable options, which default to an empty object. The loader returns handles in input order; raw descriptors are not accepted by transformSync. See [Loading Wasm plugins](/guide/plugins/using-plugins#loading-wasm-plugins).

Wasm plugin loading requires a little-endian target. Loading a plugin on a big-endian target such as `s390x-unknown-linux-gnu` throws an error.

If a Wasm plugin traps, `transformSync` throws an `Error` and disables the shared Wasm instance. Discard every handle returned by that `loadWasmPlugins` call. Plugins loaded in other batches can still run. After addressing the cause of the trap, call `loadWasmPlugins` again and retry with the new handles.

JavaScript visitor descriptors have the following fields:

| Field | Type | Default | Behavior |
| --- | --- | --- | --- |
| `name` | `string` | Required | Identifier for the plugin. |
| `stage` | `"afterParse" \| "beforeCodegen"` | `"afterParse"` | Run before built-in transforms (`"afterParse"`) or after them, just before printing (`"beforeCodegen"`). |
| `semantic` | `boolean` | `false` | Enable read-only [Semantic](/api/javascript/semantic) helpers on the visitor context (`PluginContext`). |
| `visitor` | [`WalkHooks`](/api/javascript/walk#hooks) | Required | Synchronous AST visitor hooks. |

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

Use `mergePlugins(plugins)` to combine multiple non-semantic plugins from the same stage into a single walk. See [Using plugins](/guide/plugins/using-plugins) for pass scheduling and `mergePlugins`, and [JavaScript plugins](/guide/plugins/javascript) for authoring plugins, error behavior, and source maps.

## TransformerConfig

| Option | Type | Default | Behavior |
| --- | --- | --- | --- |
| [`filename`](#transformer-filename) | `string` | Shared `filename` | Override the filename used by transforms, including JSX development metadata. |
| [`target`](#target) | `string \| string[] \| Record<Engine, string>` | None | Target environment for ECMAScript lowering. |
| [`typescript`](#typescript) | `boolean \| TypeScriptConfig` | Enabled for all TypeScript language variants | Strip and lower TypeScript syntax. |
| [`jsx`](#jsx) | `boolean \| JsxConfig` | Enabled for `"jsx"`, `"tsx"` | Transform JSX syntax. |
| [`decorators`](#decorators) | `boolean \| DecoratorConfig` | `false` | Transform decorator syntax. |
| [`module`](#module) | `ModuleConfig` | `"preserve"` | Convert ES modules to another module format or preserve them. |
| [`features`](#features) | `Partial<Record<Feature, boolean>>` | `{}` | Enable or disable individual syntax transforms. |
| [`assumptions`](#assumptions) | `Assumptions` | All `false` | Enable Babel-compatible assumptions for smaller or faster output. |
| [`polyfill`](#polyfill) | `false \| PolyfillConfig` | `false` | Inject `core-js@3` polyfills for the target environment. |
| [`define`](#define) | `Record<string, string>` | `{}` | Replace unshadowed global identifiers, static property chains, and `typeof` expressions with parsed JavaScript expressions. |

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

`target` currently lowers ES2016–ES2022 and supported RegExp syntax. ES2015 and older syntax is not lowered, and `"es3"` / `"es5"` or invalid Browserslist queries throw a `DiagnosticError`.

### typescript

Type: `boolean | TypeScriptConfig`

The transform runs by default for all TypeScript language variants. Pass `false` to keep TypeScript syntax in the output.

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

### define

Type: `Record<string, string>`

Default: `{}`

Replaces unshadowed global identifiers, static property chains (including `import.meta.*` and computed string reads such as `process.env["NODE_ENV"]`), and `typeof` expressions with parsed JavaScript expressions.

Values are parsed as JavaScript expressions rather than raw strings, so string literal replacements must be quoted (for example `JSON.stringify("production")`).

```js
import { transformSync } from "@swc-next/core";

const output = transformSync(
  'if (__DEV__) console.log(process.env.NODE_ENV, typeof window);',
  {
    transformer: {
      define: {
        __DEV__: "false",
        "process.env.NODE_ENV": JSON.stringify("production"),
        "typeof window": JSON.stringify("object"),
      },
    },
  },
);
```

Invalid define keys or unparseable expression values return an error diagnostic (throwing `DiagnosticError` in `transformSync`).

## JsOutput

```ts
interface SourceMap {
  version: number;
  sources: string[];
  sourcesContent: string[];
  names: string[];
  mappings: string;
}

interface JsOutput {
  code: string;
  map?: SourceMap;
  diagnostics?: Diagnostic[];
}
```

| Field | Contents |
| --- | --- |
| `code` | Transformed JavaScript (or TypeScript/JSX when preserved). |
| `map` | Source Map v3 object when `sourceMap` is `true`; absent otherwise. |
| `diagnostics` | Warnings, hints, and informational diagnostics in emission order, including those from Wasm plugins. Absent when there are none. If an error occurs, the full list is attached to the thrown `DiagnosticError` instead. |
