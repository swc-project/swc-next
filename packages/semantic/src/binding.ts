import { ReferenceSpace } from "@swc-next/protocol/semantic";
import type { Node } from "@swc-next/types";

import type { Reference } from "./reference.js";
import type { Scope } from "./scope.js";
import type { Semantic } from "./semantic.js";
import { type BindingKindName, bindingKindName } from "./types.js";

/**
 * A declared binding in the semantic model.
 */
export class Binding<TNode = Node> {
  readonly #semantic: Semantic<TNode>;
  readonly #id: number;
  #references: readonly Reference<TNode>[] | null = null;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.#id = id;
  }

  /** Immutable original identifier spelling captured at snapshot time. */
  get name(): string {
    const raw = this.#semantic.raw;
    const declId = raw.symbolPrimaryDeclaration(this.#id);
    return this.#semantic.resolveNodeName(raw.declNode(declId)) ?? "";
  }

  /** Coarse declaration kind of this binding. */
  get kind(): BindingKindName {
    return bindingKindName(this.#semantic.raw.bindingKind(this.#id));
  }

  /** Primary declaration `Identifier` AST node. */
  get node(): TNode | undefined {
    const nodeId = this.#semantic.raw.symbolDeclNode(this.#id);
    return nodeId === -1 ? undefined : this.#semantic.resolveNode(nodeId);
  }

  /** Scope owning this binding's primary declaration. */
  get scope(): Scope<TNode> {
    return this.#semantic.getScope(this.#semantic.raw.symbolScope(this.#id));
  }

  /** All resolved references targeting this binding in source order. */
  get references(): readonly Reference<TNode>[] {
    if (this.#references === null) {
      const raw = this.#semantic.raw;
      const count = raw.symbolUseCount(this.#id);
      const list: Reference<TNode>[] = new Array(count);
      for (let i = 0; i < count; i++) {
        list[i] = this.#semantic.getReference(raw.symbolUseAt(this.#id, i));
      }
      this.#references = list;
    }
    return this.#references;
  }

  /** Whether this binding has at least one resolved reference. */
  get isReferenced(): boolean {
    return this.#semantic.raw.symbolUseCount(this.#id) > 0;
  }

  /** Whether this binding has no write references and at most one runtime value declaration. */
  get isConstant(): boolean {
    return this.#semantic.raw.isConstantBinding(this.#id);
  }

  /** Whether this binding is visible in runtime value space. */
  get isValue(): boolean {
    return this.#semantic.raw.symbolVisibleIn(this.#id, ReferenceSpace.Value);
  }

  /** Whether this binding is visible in TypeScript type space. */
  get isType(): boolean {
    return this.#semantic.raw.symbolVisibleIn(this.#id, ReferenceSpace.Type);
  }
}
