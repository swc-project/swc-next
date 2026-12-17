import type { AstNode, NodeType, WalkContext, WalkHooks } from "@swc-next/walker";
import type { Binding, Scope } from "@swc-next/types/semantic";
import type { Node, Program } from "@swc-next/types";
export type * from "@swc-next/types";
export type * from "@swc-next/types/semantic";
export * from "@swc-next/walker";

import type {
  Diagnostic,
  GeneratorConfig,
  GenerateOutput,
  ParserConfig,
  TransformApiOptions as BindingTransformApiOptions,
  TransformerConfig,
  JsOutput,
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
  JsOutput,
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

export type ModuleConfig = NonNullable<TransformerConfig["module"]>;

export type GenerateApiOptions = GeneratorConfig;

export interface ParseApiOptions extends ParserConfig {
  /** Return diagnostics and the recovered AST instead of throwing the first diagnostic. @default false */
  errorRecovery?: boolean;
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
}

export declare function parseSync(
  source: string,
  options?: ParseApiOptions | undefined | null,
): ParseResult;

export declare function generateSync(
  program: Program,
  options?: GenerateApiOptions | undefined | null,
): GenerateOutput;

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

/** Traversal context for `semantic: true` plugins, exposing `scope` and `bindingOf`. */
export interface PluginContext<State = unknown, TNode extends AstNode = Node>
  extends WalkContext<State, TNode> {
  /** Enclosing lexical scope of the current node. */
  readonly scope: Scope<TNode>;
  /**
   * Look up the binding for a declaration `Identifier` or resolved reference
   * `Identifier` / `JSXIdentifier`. Returns `null` for unresolved globals,
   * property names, or newly created nodes.
   */
  bindingOf(node: TNode): Binding<TNode> | null;
}

export type PluginWalkHandler<
  TNode extends AstNode = AstNode,
  State = unknown,
  TreeNode extends AstNode = Node,
> = (node: TNode, context: PluginContext<State, TreeNode>) => void;

export type PluginWalkHook<
  TNode extends AstNode = AstNode,
  State = unknown,
  TreeNode extends AstNode = Node,
> =
  | PluginWalkHandler<TNode, State, TreeNode>
  | {
      enter?: PluginWalkHandler<TNode, State, TreeNode>;
      leave?: PluginWalkHandler<TNode, State, TreeNode>;
    };

type NodeOfType<TNode extends AstNode, Type extends NodeType> = TNode extends unknown
  ? Type extends TNode["type"]
    ? TNode["type"] extends Type
      ? TNode
      : TNode & { type: Type }
    : never
  : never;

type SemanticAliases<TNode extends AstNode> = {
  Function: Extract<
    TNode,
    {
      type:
        | "FunctionDeclaration"
        | "FunctionExpression"
        | "ArrowFunctionExpression"
        | "TSDeclareFunction"
        | "TSEmptyBodyFunctionExpression";
    }
  >;
  Class: Extract<TNode, { type: "ClassDeclaration" | "ClassExpression" }>;
};

export type PluginHooks<State = unknown, TNode extends AstNode = Node> = {
  [Type in TNode["type"]]?: PluginWalkHook<NodeOfType<TNode, Type>, State, TNode>;
} & {
  enter?: PluginWalkHandler<TNode, State, TNode>;
  leave?: PluginWalkHandler<TNode, State, TNode>;
} & {
  [Alias in keyof SemanticAliases<TNode>]?: PluginWalkHook<
    SemanticAliases<TNode>[Alias],
    State,
    TNode
  >;
};

/** Synchronous AST plugin. Consecutive non-semantic plugins in the same stage share one pass; `semantic: true` plugins run in isolated passes with `ctx.scope` and `ctx.bindingOf`. */
export type JsPlugin =
  | {
      name: string;
      /** Run before built-in transforms (default) or after them, just before printing. */
      stage?: "afterParse" | "beforeCodegen";
      semantic?: false;
      visitor: WalkHooks<unknown, Node>;
    }
  | {
      name: string;
      /** Run before built-in transforms (default) or after them, just before printing. */
      stage?: "afterParse" | "beforeCodegen";
      semantic: true;
      visitor: PluginHooks<unknown, Node>;
    };

export interface TransformApiOptions extends BindingTransformApiOptions {
  plugins?: readonly JsPlugin[];
}
