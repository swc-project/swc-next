import type { Node } from "@swc-next/types";

import type { Scope } from "./scope.js";
import type { Semantic } from "./semantic.js";

/**
 * A single identifier reference site in the semantic model.
 */
export class Reference<TNode = Node> {
  readonly #semantic: Semantic<TNode>;
  readonly #id: number;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.#id = id;
  }

  /** Referencing `Identifier` / `JSXIdentifier` AST node. */
  get node(): TNode | undefined {
    return this.#semantic.resolveNode(this.#semantic.raw.refNode(this.#id));
  }

  /** Enclosing lexical scope of this reference. */
  get scope(): Scope<TNode> {
    return this.#semantic.getScope(this.#semantic.raw.refScope(this.#id));
  }

  /** Whether evaluating this reference reads the binding. */
  get isRead(): boolean {
    return this.#semantic.raw.isRefRead(this.#id);
  }

  /** Whether evaluating this reference writes to the binding. */
  get isWrite(): boolean {
    return this.#semantic.raw.isRefWrite(this.#id);
  }

  /** Whether this reference occurs in a TypeScript type position. */
  get isType(): boolean {
    return this.#semantic.raw.isTypeRef(this.#id);
  }
}
