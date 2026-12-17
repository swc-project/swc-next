import type { Identifier, Node } from "@swc-next/types";
import type { Binding, Reference, Scope } from "@swc-next/types/semantic";
import type { SemanticBuffer } from "./decode.js";

export interface SemanticNodeResolver<TNode = Node> {
  getNode?(nodeId: number): TNode | undefined;
  getNodeId?(node: TNode): number | undefined;
  getNodeName?(nodeId: number): string | undefined;
}

export interface SemanticOptions<TNode = Node> {
  resolver?: SemanticNodeResolver<TNode>;
}

export class SemanticView<TNode = Node> {
  readonly raw: SemanticBuffer;
  readonly rootScope: Scope<TNode>;

  constructor(
    buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
    options?: SemanticOptions<TNode>,
  );

  ownScopeOf(node: TNode): Scope<TNode> | null;
  bindingOf(node: TNode): Binding<TNode> | null;
  referenceOf(node: TNode): Reference<TNode> | null;
  generateUid(name?: string): string;
  generateUidIdentifier(name?: string): Identifier;
}

export function createSemantic<TNode = Node>(
  buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
  options?: SemanticOptions<TNode>,
): SemanticView<TNode>;
