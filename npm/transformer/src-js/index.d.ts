import type { MergedWalkHooks, WalkContext, WalkHooks } from "@swc-next/walker";
import type { Binding, Reference, Scope } from "@swc-next/types/semantic";
import type { Node } from "@swc-next/types";
export type * from "@swc-next/types/semantic";
import type {
  TransformApiOptions as BindingTransformApiOptions,
  TransformerConfig,
  JsOutput,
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
  JsOutput,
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

export type ModuleConfig = NonNullable<TransformerConfig["module"]>;

/** Transform JavaScript or TypeScript source synchronously.
 * Without active plugins, syntax and transform diagnostics are returned in `diagnostics`.
 * With active plugins, invalid input, enabled semantic errors, or errors from built-in
 * transforms throw SyntaxError before later hooks.
 * Source maps and preserved comments use positions in the original source.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;

/** Traversal context for `semantic: true` plugins, exposing `scope`, `referenceOf`, and `bindingOf`. */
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
}

/** Non-semantic synchronous AST plugin. */
export interface PlainJsPlugin {
  name: string;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: "afterParse" | "beforeCodegen";
  semantic?: false;
  visitor: WalkHooks<unknown, Node> | MergedWalkHooks<unknown>;
}

/** Semantic synchronous AST plugin with `ctx.scope`, `ctx.referenceOf`, and `ctx.bindingOf`. */
export interface SemanticJsPlugin {
  name: string;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: "afterParse" | "beforeCodegen";
  semantic: true;
  visitor: WalkHooks<unknown, Node, PluginContext> | MergedWalkHooks<unknown>;
}

/** Synchronous AST plugin. Each plugin runs its own walk in array order; `semantic: true` plugins run in isolated passes with `ctx.scope` and `ctx.bindingOf`. */
export type JsPlugin = PlainJsPlugin | SemanticJsPlugin;

/**
 * Merge non-semantic plugins in the same stage into a single plugin that runs in one walk.
 * Throws a `TypeError` if any plugin enables `semantic: true` or if plugins have different stages.
 */
export declare function mergePlugins(plugins: readonly PlainJsPlugin[]): PlainJsPlugin;

export interface TransformApiOptions extends BindingTransformApiOptions {
  plugins?: readonly JsPlugin[];
}
