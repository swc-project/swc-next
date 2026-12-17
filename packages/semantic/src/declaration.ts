import type { Node } from "@swc-next/types";

import type { Binding } from "./binding.js";
import type { Scope } from "./scope.js";
import type { Semantic } from "./semantic.js";

/**
 * One declaration site contributing to a {@link Binding}.
 */
export class Declaration<TNode = Node> {
  readonly id: number;
  readonly #semantic: Semantic<TNode>;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.id = id;
  }

  get nodeId(): number {
    return this.#semantic.raw.declNode(this.id);
  }

  get node(): TNode | undefined {
    return this.#semantic.resolveNode(this.nodeId);
  }

  get name(): string | undefined {
    return this.#semantic.resolveNodeName(this.nodeId);
  }

  get symbolId(): number {
    return this.#semantic.raw.declSymbol(this.id);
  }

  get binding(): Binding<TNode> {
    return this.#semantic.getBinding(this.symbolId);
  }

  get scopeId(): number {
    return this.#semantic.raw.declScope(this.id);
  }

  get scope(): Scope<TNode> {
    return this.#semantic.getScope(this.scopeId);
  }

  get flags(): number {
    return this.#semantic.raw.declFlags(this.id);
  }
}
