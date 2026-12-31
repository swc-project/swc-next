import type { MergedWalkHooks, WalkContext, WalkHooks } from "@swc-next/walker";
import type { ModuleRecord } from "@swc-next/types/module";
import type { Binding, BindingDeclaration, Reference, Scope, Semantic } from "@swc-next/types/semantic";
import type { Node, Program } from "@swc-next/types";
export type * from "@swc-next/types";
export type * from "@swc-next/types/module";
export type * from "@swc-next/types/semantic";
export * from "@swc-next/walker";

import type {
  Diagnostic,
  GeneratorConfig,
  GenerateOutput,
  ParserConfig,
  TransformApiOptions as BindingTransformApiOptions,
  TransformerConfig,
  JsOutput as BindingJsOutput,
} from "./binding.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export type {
  AmdModuleConfig,
  Assumptions,
  CommentMode,
  CommonJsModuleConfig,
  DecoratorConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  GenerateOutput,
  JsxConfig,
  ParserConfig,
  PolyfillConfig,
  PreserveModuleConfig,
  ReactRefreshConfig,
  SourceMap,
  SystemJsModuleConfig,
  TransformerConfig,
  TypeScriptConfig,
  UmdModuleConfig,
} from "./binding.js";

export interface JsOutput extends BindingJsOutput {
  /** Non-error diagnostics in emission order. Absent when there are none. */
  diagnostics?: Diagnostic[];
}

export interface DiagnosticError extends SyntaxError {
  readonly diagnostics: Diagnostic[];
}

export type ModuleConfig = NonNullable<TransformerConfig["module"]>;

export type GenerateApiOptions = GeneratorConfig;

export interface ParseApiOptions extends ParserConfig {
  /** Return diagnostics and the recovered AST instead of throwing a `DiagnosticError`. @default false */
  errorRecovery?: boolean;
  /** Analyze scopes, bindings, and references and attach a read-only `semantic` snapshot to the result. @default false */
  semantic?: boolean;
}

export interface Comment {
  type: "Line" | "Block";
  value: string;
  start: number;
  end: number;
}

export interface ParseResult {
  readonly program: Program;
  readonly comments: Comment[];
  /** Parser diagnostics and, when semanticErrors is enabled, semantic early errors. Decoded lazily. */
  readonly diagnostics: Diagnostic[];
  /** Syntactic ECMAScript module metadata for the parsed file. Computed lazily. */
  readonly module: ModuleRecord;
}

export interface SemanticParseResult extends ParseResult {
  /** Read-only semantic snapshot for the parsed AST. */
  readonly semantic: Semantic;
}

export declare function parseSync(
  source: string,
  options: ParseApiOptions & { semantic: true },
): SemanticParseResult;
export declare function parseSync(
  source: string,
  options?: (ParseApiOptions & { semantic?: false | undefined }) | undefined | null,
): ParseResult;
export declare function parseSync(
  source: string,
  options?: ParseApiOptions | undefined | null,
): ParseResult & { readonly semantic?: Semantic };

export declare function generateSync(
  program: Program,
  options?: GenerateApiOptions | undefined | null,
): GenerateOutput;

/** Transform JavaScript or TypeScript source synchronously.
 * Error diagnostics throw a `DiagnosticError` (`SyntaxError` with `diagnostics` attached).
 * Source maps and preserved comments use positions in the original source.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;

/** Traversal context for `semantic: true` plugins, exposing `scope`, `referenceOf`, `bindingOf`, and `declarationOf`. */
export interface PluginContext extends WalkContext<unknown, Node> {
  /** Enclosing lexical scope of the current node. */
  readonly scope: Scope<Node>;
  /**
   * Look up the reference at `node` (only returns non-null for reference
   * `Identifier` / `JSXIdentifier` sites; returns `null` for declarations,
   * property names, labels, or newly created nodes).
   */
  referenceOf(node: Node): Reference<Node> | null;
  /**
   * Look up the binding for a declaration node (`Identifier` / `TSEnumMember`)
   * or resolved reference (`Identifier` / `JSXIdentifier`). Returns `null` for
   * unresolved globals, property names, or newly created nodes.
   */
  bindingOf(node: Node): Binding<Node> | null;
  /**
   * Look up per-declaration metadata for a declaration node (e.g. an entry of
   * `binding.declarations` or `ref.declarations`), or `null` otherwise.
   */
  declarationOf(node: Node): BindingDeclaration<Node> | null;
}

/** Non-semantic synchronous AST plugin. */
export interface PlainJsPlugin {
  name: string;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: "afterParse" | "beforeCodegen";
  semantic?: false;
  visitor: WalkHooks<unknown, Node> | MergedWalkHooks<unknown>;
}

/** Semantic synchronous AST plugin with `ctx.scope`, `ctx.referenceOf`, `ctx.bindingOf`, and `ctx.declarationOf`. */
export interface SemanticJsPlugin {
  name: string;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: "afterParse" | "beforeCodegen";
  semantic: true;
  visitor: WalkHooks<unknown, Node, PluginContext> | MergedWalkHooks<unknown>;
}

/** A trusted SWC Next Wasm plugin built against the matching plugin SDK. */
export interface WasmPlugin {
  name: string;
  stage?: "afterParse" | "beforeCodegen";
  /** Must be explicitly true: the host trusts the plugin's output AST. */
  trusted: boolean;
  semantic?: false;
  source: Uint8Array | ArrayBuffer;
  /** JSON-serializable guest options. Defaults to an empty object. */
  options?: unknown;
}

/** A synchronous transform exported by a loaded Wasm instance. */
export declare class LoadedWasmPlugin {
  private constructor();
  private readonly instance: object;
  private readonly plugin_index: number;
  readonly type: "wasm";
  readonly name: string;
  readonly stage: "afterParse" | "beforeCodegen";
  readonly semantic: false;
}

/**
 * Load plugins into one shared instance on a little-endian target.
 * Reuse the handles across `transformSync` calls on the same binding.
 * A plugin trap throws an `Error` and invalidates every handle from this call.
 * After addressing the failure, reload the batch and retry with the new handles.
 */
export declare function loadWasmPlugins(plugins: readonly WasmPlugin[]): Promise<LoadedWasmPlugin[]>;

/** Synchronous AST plugin. Each JS plugin runs its own walk in array order; `semantic: true` plugins run in isolated passes with semantic helpers on `ctx`. */
export type JsPlugin = PlainJsPlugin | SemanticJsPlugin | LoadedWasmPlugin;

/**
 * Merge non-semantic plugins in the same stage into a single plugin that runs in one walk.
 * Throws a `TypeError` if any plugin enables `semantic: true` or if plugins have different stages.
 */
export declare function mergePlugins(plugins: readonly PlainJsPlugin[]): PlainJsPlugin;

export interface TransformApiOptions extends BindingTransformApiOptions {
  plugins?: readonly JsPlugin[];
}
