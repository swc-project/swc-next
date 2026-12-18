import type { Identifier, Node } from "@swc-next/types";
import type { Binding, Reference, Scope } from "@swc-next/types/semantic";
import type { SemanticBuffer } from "./decode.js";

export class SemanticView<TNode extends object = Node> {
  readonly raw: SemanticBuffer;
  readonly nodesById: TNode[];
  readonly nodeIds: WeakMap<TNode, number>;
  readonly nodeNames: string[];
  readonly rootScope: Scope<TNode>;

  constructor(buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView);

  ownScopeOf(node: TNode): Scope<TNode> | null;
  bindingOf(node: TNode): Binding<TNode> | null;
  referenceOf(node: TNode): Reference<TNode> | null;
  generateUid(name?: string): string;
  generateUidIdentifier(name?: string): Identifier;
}

export function createSemantic<TNode extends object = Node>(
  buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
): SemanticView<TNode>;
