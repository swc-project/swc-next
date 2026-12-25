# SWC Transformer Divergences (ADRs)

`swc_next_ecma_transformer_v1` aims for high compatibility with legacy SWC's transformer, but intentionally diverges where legacy transform behavior reflects outdated ecosystems, deprecated runtimes, or pre-standard tooling.

**Guiding rule:** Intentional divergences from legacy SWC's transformer are introduced strictly for **modernity**—aligning transform defaults and semantics with modern ECMAScript, TypeScript, React, Babel 8, and Node.js standards rather than preserving legacy workarounds by default.

## ADR-001: Modern JSX options (`sourceSelf`, `pure`, `displayName`) and automatic default

- **Legacy SWC transformer:** Defaults JSX to `classic` (`React.createElement`); always injects `__source`/`__self` when `development: true`; unconditionally emits `/*#__PURE__*/` annotations and `createReactClass` `displayName`; exposes historical `useBuiltIns` and `useSpread` flags.
- **v1 transformer:**
  - Public API defaults `jsx.runtime` to `"automatic"` (`react/jsx-runtime`) for omitted `jsx`, `jsx: true`, and `jsx: {}`.
  - Supports independent `sourceSelf` (default `false` in public API), `pure`, and `displayName` (default `false` in public API) switches.
  - Omits `useBuiltIns` and `useSpread` from public options.
- **Rationale:** Aligns with React 19 and Babel 8. Modern React uses the automatic runtime and native Owner Stacks instead of `__source`/`__self` in development, making `sourceSelf: false` a smaller, faster default while keeping opt-in support for React 18 and custom runtimes. `createReactClass` is obsolete, so `displayName` is opt-in.

## ADR-002: TypeScript JSX factory import retention respects preserved JSX and runtime

- **Legacy SWC transformer:** Skips `typescript::tsx` factory import analysis whenever JSX lowering is disabled (`runtime: "preserve"`), causing factory imports such as `import { h } from "preact"` to be erased. Conversely, when JSX lowering is enabled with `runtime: "automatic"`, it still conservatively retains `React` (or configured `pragma`) imports.
- **v1 transformer:** Runs TSX factory import analysis whenever the AST language is TSX, regardless of whether JSX lowering is enabled, and respects the active JSX runtime (`classic` vs `automatic`) and `@jsxRuntime` pragmas:
  - When JSX is preserved (`jsx: false`), configured `jsxPragma` / `jsxPragmaFrag` imports are retained under classic semantics for downstream transforms (unless overridden by a file-header `@jsxRuntime automatic` pragma).
  - Under `automatic` runtime (when JSX lowering is enabled), unused classic factory imports (such as `import React from "react"`) are erased.
- **Rationale:** Modern pipelines frequently separate TypeScript stripping from JSX lowering (or use React's automatic runtime). TypeScript erasure should neither break downstream classic JSX transforms nor leave dead `React` imports in automatic-runtime output.

## ADR-003: Standard (`2023-11`) decorators as default

- **Legacy SWC transformer:** Defaults to legacy experimental decorators when decorators are enabled without an explicit version.
- **v1 transformer:** Defaults `decorators.version` to `"2023-11"`. Legacy decorators and `emitDecoratorMetadata` remain available via `version: "legacy"`.
- **Rationale:** Matches the TC39 Stage 3 decorator specification and TypeScript 5+ default decorator semantics.

## ADR-004: File-header-only JSX pragma comment scanning

- **Legacy SWC transformer:** JSX lowering scans leading comments on subsequent top-level statements after the first statement until a `@jsx*` directive is found, while TypeScript TSX import retention only scans file-header comments.
- **v1 transformer:** Both TypeScript TSX import retention and JSX lowering only scan file-header leading block comments before the first directive or statement.
- **Rationale:** Matches `tsc` and SWC Next v2, and ensures TypeScript factory import retention and JSX lowering always agree on per-file pragma directives.

## ADR-005: Remove Flow-specific cleanup from the TypeScript transform (`flow_syntax`)

- **Legacy SWC transformer:** Exposes an internal `flow_syntax` flag on `typescript::Config` to repurpose the TypeScript pass for Flow-parsed ASTs, adding Flow-specific behavior for empty exports, enum default values, component arrow functions, static `constructor` method/accessor keys, and module `await` binding renaming.
- **v1 transformer:** Omits `flow_syntax` and all Flow-specific branches from the TypeScript transform.
- **Rationale:** SWC Next does not support Flow syntax in its parser, and coupling Flow-specific workarounds into the core TypeScript pass adds unnecessary complexity and maintenance cost. If Flow support is needed in the future, we will consider a better way to implement it (for example, using plugins) rather than embedding Flow logic inside the TypeScript transform.

## ADR-006: Modern `core-js@3`-only polyfill pass (`polyfill`)

- **Legacy SWC transformer:** Bundles `core-js@2`, `core-js@3`, and `regenerator-runtime` inside `swc_ecma_preset_env`'s flat `env` config; defaults `coreJs` to `3.0.0` when omitted; mixes syntax transforms and `core-js` modules in a single untagged `env.include`/`env.exclude` array; exposes an unused `env.skip` field.
- **v1 transformer:**
  - Ports only `core-js@3` (`entry` and `usage` modes) into a dedicated `polyfill` module and drops `core-js@2` and `regenerator-runtime` support.
  - Separates polyfill options (`PolyfillConfig` / `PolyfillOptions`) from syntax lowering (`EnvConfig`), replaces mixed `include`/`exclude` arrays with validated, deduplicated module overrides (`modules: BTreeMap<String, bool>`), and emits imports in deterministic sorted order across both debug and release builds.
  - Rejects non-3.x `core-js` versions and `EsVersion` polyfill targets during config resolution; when no target is configured, defaults to modern `esnext` semantics (no automatic polyfills injected unless a target or explicit `modules` override is provided).
- **Rationale:** Aligns with Babel 8 (which decouples polyfill injection from `@babel/preset-env`) and modern `core-js@3` ecosystems. Dropping obsolete `core-js@2` and `regenerator-runtime` avoids dead data tables and maintenance overhead, while explicit validation eliminates silent misconfigurations.

## ADR-007: Erase TypeScript declaration files (`.d.ts`) completely

- **Legacy SWC transformer:** Runs normal TypeScript stripping on declaration files (`Lang::Dts`), which strips `declare` declarations and type-only constructs but leaves behind statements such as `export default value;`, `export { ... } from ...;`, `export {};`, directives, and comments, and still runs downstream passes (such as module lowering).
- **v1 transformer:** When `typescript` is enabled and `ast.lang() == Lang::Dts`, clears the program's directives, body, hashbang, and attached comments, and returns immediately without running downstream passes.
- **Rationale:** Matches `tsc` and SWC Next v2 semantics—TypeScript declaration files (`.d.ts`, `.d.mts`, `.d.cts`, `.d.<ext>.ts`) describe ambient types and should never emit JavaScript output.

## ADR-008: Always emit `cjs-module-lexer` export interop annotations in CommonJS

- **Legacy SWC transformer:** Exposes `module.exportInteropAnnotation`, defaulting to `true` only when `importInterop` is `"node"` and `false` otherwise (`"swc"` / `"babel"` / `"none"`).
- **v1 transformer:** Always emits `cjs-module-lexer` static export annotations (`0 && (module.exports = { ... });` when there are multiple named exports, and `0 && __export(require("..."));` for `export *` re-exports) in CommonJS output, and omits the `exportInteropAnnotation` option.
- **Rationale:** Node.js relies on `cjs-module-lexer` (whose supported patterns are frozen) to statically detect named exports when native ESM imports a compiled CommonJS module. Because v1 CommonJS uses `_export(exports, { ... })` and `_export_star(...)` helpers that `cjs-module-lexer` cannot analyze on its own, emitting the dead-code annotations unconditionally ensures out-of-the-box Node.js ESM/CJS interop with zero runtime cost—matching esbuild and Bun—without requiring users to discover and toggle a compiler-specific flag.

## ADR-009: Unified `define` map instead of legacy `optimizer.globals`

- **Legacy SWC transformer:** Splits global replacement configuration across `jsc.transform.optimizer.globals.{vars, envs, typeofs}`, reads host process environment variables implicitly when `envs` is a list, wraps `typeofs` values as raw strings instead of parsing them as expressions, matches arbitrary AST expressions in `global_exprs` without checking whether the root identifier is shadowed, and panics when a configured expression fails to parse.
- **v1 transformer:**
  - Exposes a single `define` (`BTreeMap<String, String>`) map supporting unshadowed global identifiers, static property chains (including `import.meta.*` and computed string property reads such as `process.env["NODE_ENV"]`), and `typeof` expressions, where every value is parsed as a JavaScript expression.
  - Omits implicit host `std::env::vars()` reading (`envs`) so transforms remain pure, deterministic, and consistent across native and Wasm targets.
  - Checks lexical binding shadowing on the root identifier of member chains and `typeof` expressions, guards against cyclic transitive definitions, and reports invalid keys or values as error diagnostics instead of panicking.
- **Rationale:** Modern bundlers and compilers converge on a single explicit `define: Record<string, string>` surface where callers pass any environment values explicitly. Unifying keys and expression-parsed values removes legacy `vars`/`envs`/`typeofs` overlap, keeps compilation deterministic across hosts and Wasm, and turns misconfigurations into structured diagnostics.
