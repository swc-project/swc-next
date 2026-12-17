import {
  BindingKind,
  type BindingKindValue,
  ScopeKind,
  type ScopeKindValue,
} from "@swc-next/protocol/semantic";
import type { Node } from "@swc-next/types";

export type ScopeKindName =
  | "global"
  | "module"
  | "function"
  | "block"
  | "class"
  | "staticBlock"
  | "with"
  | "tsModule";

export type BindingKindName =
  | "var"
  | "let"
  | "const"
  | "param"
  | "catch"
  | "function"
  | "class"
  | "import"
  | "type";

/**
 * Adapter connecting numeric `NodeId`s in the semantic buffer to JavaScript
 * AST node objects and immutable identifier spellings.
 */
export interface SemanticNodeResolver<TNode = Node> {
  /** Resolve a `NodeId` to its JavaScript AST node, if available. */
  getNode?(nodeId: number): TNode | undefined;
  /** Resolve a JavaScript AST node to its `NodeId`, or `undefined` / `-1` if unknown. */
  getNodeId?(node: TNode): number | undefined;
  /**
   * Resolve the immutable original identifier spelling for `nodeId`.
   *
   * When omitted, falls back to reading `.name` from `getNode(nodeId)`.
   */
  getNodeName?(nodeId: number): string | undefined;
}

export interface SemanticOptions<TNode = Node> {
  resolver?: SemanticNodeResolver<TNode>;
}

export function scopeKindName(kind: ScopeKindValue): ScopeKindName {
  switch (kind) {
    case ScopeKind.Global:
      return "global";
    case ScopeKind.Module:
      return "module";
    case ScopeKind.Function:
    case ScopeKind.FunctionBody:
      return "function";
    case ScopeKind.Class:
      return "class";
    case ScopeKind.StaticBlock:
      return "staticBlock";
    case ScopeKind.With:
      return "with";
    case ScopeKind.TsModule:
      return "tsModule";
    default:
      return "block";
  }
}

export function bindingKindName(kind: BindingKindValue): BindingKindName {
  switch (kind) {
    case BindingKind.Var:
    case BindingKind.Namespace:
      return "var";
    case BindingKind.Let:
      return "let";
    case BindingKind.Const:
    case BindingKind.Enum:
      return "const";
    case BindingKind.Param:
      return "param";
    case BindingKind.Catch:
      return "catch";
    case BindingKind.Function:
      return "function";
    case BindingKind.Class:
      return "class";
    case BindingKind.Import:
      return "import";
    default:
      return "type";
  }
}
