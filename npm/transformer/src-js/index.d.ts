import type { MergedWalkHooks, WalkContext, WalkHooks } from "@swc-next/walker";
import type { Binding, BindingDeclaration, Reference, Scope } from "@swc-next/types/semantic";
import type { Node } from "@swc-next/types";
export type * from "@swc-next/types/semantic";
import type {
  Diagnostic,
  TransformApiOptions as BindingTransformApiOptions,
  TransformerConfig,
  JsOutput as BindingJsOutput,
} from "./binding.js";

export type {
  AmdModuleConfig,
  Assumptions,
  CommentMode,
  CommonJsModuleConfig,
  DecoratorConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  JsxConfig,
  Lang,
  ParserConfig,
  PolyfillConfig,
  PreserveModuleConfig,
  ReactRefreshConfig,
  SourceMap,
  SourceType,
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
   * Look up the binding for a declaration `Identifier` or resolved reference
   * `Identifier` / `JSXIdentifier`. Returns `null` for unresolved globals,
   * property names, or newly created nodes.
   */
  bindingOf(node: Node): Binding<Node> | null;
  /**
   * Look up per-declaration metadata for a declaration AST node (e.g. an entry
   * of `binding.declarations` or `ref.declarations`). Returns `null` for
   * reference sites, non-declarations, or newly created nodes.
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

/** Synchronous AST plugin. Each JS plugin runs its own walk in array order; `semantic: true` plugins run in isolated passes with `ctx.scope` and `ctx.bindingOf`. */
export type JsPlugin = PlainJsPlugin | SemanticJsPlugin | LoadedWasmPlugin;

/**
 * Merge non-semantic plugins in the same stage into a single plugin that runs in one walk.
 * Throws a `TypeError` if any plugin enables `semantic: true` or if plugins have different stages.
 */
export declare function mergePlugins(plugins: readonly PlainJsPlugin[]): PlainJsPlugin;

export interface TransformApiOptions extends BindingTransformApiOptions {
  plugins?: readonly JsPlugin[];
}
