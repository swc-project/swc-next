import type { ReferenceSpaceValue } from "@swc-next/protocol/semantic";
import type { Node } from "@swc-next/types";

import type { Binding } from "./binding.js";
import type { Scope } from "./scope.js";
import type { Semantic } from "./semantic.js";
import { type ReferenceSpaceName, referenceSpaceName } from "./types.js";

/**
 * A single identifier reference site in the semantic model.
 */
export class Reference<TNode = Node> {
  readonly id: number;
  readonly #semantic: Semantic<TNode>;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.id = id;
  }

  get nodeId(): number {
    return this.#semantic.raw.refNode(this.id);
  }

  get node(): TNode | undefined {
    return this.#semantic.resolveNode(this.nodeId);
  }

  get name(): string | undefined {
    return this.#semantic.resolveNodeName(this.nodeId);
  }

  /** Resolved `SymbolId`, or `null` when unresolved (e.g. a global reference). */
  get symbolId(): number | null {
    const id = this.#semantic.raw.refSymbol(this.id);
    return id === -1 ? null : id;
  }

  /** Resolved `Binding`, or `null` when unresolved. */
  get binding(): Binding<TNode> | null {
    const id = this.#semantic.raw.refSymbol(this.id);
    return id === -1 ? null : this.#semantic.getBinding(id);
  }

  get isResolved(): boolean {
    return this.#semantic.raw.refSymbol(this.id) !== -1;
  }

  get scopeId(): number {
    return this.#semantic.raw.refScope(this.id);
  }

  get scope(): Scope<TNode> {
    return this.#semantic.getScope(this.scopeId);
  }

  get flags(): number {
    return this.#semantic.raw.refFlags(this.id);
  }

  get isRead(): boolean {
    return this.#semantic.raw.isRefRead(this.id);
  }

  get isWrite(): boolean {
    return this.#semantic.raw.isRefWrite(this.id);
  }

  get isReadWrite(): boolean {
    return this.isRead && this.isWrite;
  }

  get isType(): boolean {
    return this.#semantic.raw.isTypeRef(this.id);
  }

  get rawSpace(): ReferenceSpaceValue {
    return this.#semantic.raw.refSpace(this.id);
  }

  get space(): ReferenceSpaceName {
    return referenceSpaceName(this.rawSpace);
  }
}
