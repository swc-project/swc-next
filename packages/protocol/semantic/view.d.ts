import type { Identifier, Node } from "@swc-next/types";
import type { Binding, BindingDeclaration, Reference, Scope, Semantic } from "@swc-next/types/semantic";
import type { SemanticBuffer } from "./decode.js";

export class SemanticView<TNode extends object = Node> implements Semantic<TNode> {
  readonly raw: SemanticBuffer;
  readonly nodesById: TNode[];
  readonly parentIds: Int32Array | null;
  readonly nodeNames: string[];
  readonly rootScope: Scope<TNode>;
  readonly scopes: readonly Scope<TNode>[];
  readonly bindings: readonly Binding<TNode>[];
  readonly references: readonly Reference<TNode>[];

  constructor(buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView, trackParents?: boolean);

  parentOf(node: TNode): TNode | null;
  scopeOf(node: TNode): Scope<TNode> | null;
  ownScopeOf(node: TNode): Scope<TNode> | null;
  bindingOf(node: TNode): Binding<TNode> | null;
  declarationOf(node: TNode): BindingDeclaration<TNode> | null;
  referenceOf(node: TNode): Reference<TNode> | null;
  generateUid(name?: string): string;
  generateUidIdentifier(name?: string): Identifier;
}

export function createSemantic<TNode extends object = Node>(
  buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
  trackParents?: boolean,
): SemanticView<TNode>;
