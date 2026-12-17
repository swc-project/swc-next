import {
  type BindingKindValue,
  ReferenceSpace,
  type ReferenceSpaceValue,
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
  | "static-block"
  | "with"
  | "ts-module";

export type BindingKindName =
  | "var"
  | "let"
  | "const"
  | "param"
  | "catch"
  | "function"
  | "class"
  | "import"
  | "type"
  | "enum"
  | "namespace";

export type ReferenceSpaceName = "value" | "type" | "namespace" | "typeof" | "any";

export type LookupSpace = ReferenceSpaceName | ReferenceSpaceValue;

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
      return "static-block";
    case ScopeKind.With:
      return "with";
    case ScopeKind.TsModule:
      return "ts-module";
    default:
      return "block";
  }
}

const BINDING_KIND_NAMES: readonly BindingKindName[] = [
  "var",
  "let",
  "const",
  "param",
  "catch",
  "function",
  "class",
  "import",
  "type",
  "enum",
  "namespace",
];

export function bindingKindName(kind: BindingKindValue): BindingKindName {
  return BINDING_KIND_NAMES[kind] ?? "type";
}

const REFERENCE_SPACE_NAMES: readonly ReferenceSpaceName[] = [
  "value",
  "type",
  "namespace",
  "typeof",
  "any",
];

export function referenceSpaceName(space: ReferenceSpaceValue): ReferenceSpaceName {
  return REFERENCE_SPACE_NAMES[space] ?? "value";
}

export function resolveLookupSpace(space: LookupSpace | undefined): ReferenceSpaceValue {
  if (space === undefined) return ReferenceSpace.Any;
  if (typeof space === "number") return space;
  switch (space) {
    case "value":
      return ReferenceSpace.Value;
    case "type":
      return ReferenceSpace.Type;
    case "namespace":
      return ReferenceSpace.Namespace;
    case "typeof":
      return ReferenceSpace.Typeof;
    case "any":
      return ReferenceSpace.Any;
  }
}
