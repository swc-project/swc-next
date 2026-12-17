import { ReferenceSpace } from "@swc-next/protocol/semantic";
import type { Node } from "@swc-next/types";

import type { Declaration } from "./declaration.js";
import type { Reference } from "./reference.js";
import type { Scope } from "./scope.js";
import type { Semantic } from "./semantic.js";
import {
  type BindingKindName,
  type LookupSpace,
  bindingKindName,
  resolveLookupSpace,
} from "./types.js";

/**
 * A declared symbol in the semantic model.
 */
export class Binding<TNode = Node> {
  readonly id: number;
  readonly #semantic: Semantic<TNode>;
  #declarations: readonly Declaration<TNode>[] | null = null;
  #references: readonly Reference<TNode>[] | null = null;
  #constantViolations: readonly Reference<TNode>[] | null = null;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.id = id;
  }

  get name(): string | undefined {
    const primaryNode = this.#semantic.raw.declNode(this.declarationId);
    return this.#semantic.resolveNodeName(primaryNode);
  }

  get kind(): BindingKindName {
    return bindingKindName(this.#semantic.raw.bindingKind(this.id));
  }

  get flags(): number {
    return this.#semantic.raw.symbolFlagsOf(this.id);
  }

  get declarationId(): number {
    return this.#semantic.raw.symbolPrimaryDeclaration(this.id);
  }

  get declaration(): Declaration<TNode> {
    return this.#semantic.getDeclaration(this.declarationId);
  }

  get declarations(): readonly Declaration<TNode>[] {
    if (this.#declarations === null) {
      const ids = this.#semantic.raw.symbolAllDeclarations(this.id);
      const list: Declaration<TNode>[] = new Array(ids.length);
      for (let i = 0; i < ids.length; i++) {
        list[i] = this.#semantic.getDeclaration(ids[i]);
      }
      this.#declarations = list;
    }
    return this.#declarations;
  }

  /**
   * Primary declaration's `NodeId` when that node carries a symbol identity,
   * or `null` otherwise.
   */
  get nodeId(): number | null {
    const id = this.#semantic.raw.symbolDeclNode(this.id);
    return id === -1 ? null : id;
  }

  get node(): TNode | undefined {
    const id = this.nodeId;
    return id === null ? undefined : this.#semantic.resolveNode(id);
  }

  get scopeId(): number {
    return this.#semantic.raw.symbolScope(this.id);
  }

  get scope(): Scope<TNode> {
    return this.#semantic.getScope(this.scopeId);
  }

  get isConstant(): boolean {
    return this.#semantic.raw.isConstantBinding(this.id);
  }

  get isRedeclared(): boolean {
    return this.#semantic.raw.isRedeclared(this.id);
  }

  get referenceCount(): number {
    return this.#semantic.raw.symbolUseCount(this.id);
  }

  get isReferenced(): boolean {
    return this.referenceCount > 0;
  }

  get references(): readonly Reference<TNode>[] {
    if (this.#references === null) {
      const raw = this.#semantic.raw;
      const count = raw.symbolUseCount(this.id);
      const list: Reference<TNode>[] = new Array(count);
      for (let i = 0; i < count; i++) {
        list[i] = this.#semantic.getReference(raw.symbolUseAt(this.id, i));
      }
      this.#references = list;
    }
    return this.#references;
  }

  /** Write references targeting this binding. */
  get constantViolations(): readonly Reference<TNode>[] {
    if (this.#constantViolations === null) {
      const raw = this.#semantic.raw;
      const count = raw.symbolUseCount(this.id);
      const list: Reference<TNode>[] = [];
      for (let i = 0; i < count; i++) {
        const refId = raw.symbolUseAt(this.id, i);
        if (raw.isRefWrite(refId)) {
          list.push(this.#semantic.getReference(refId));
        }
      }
      this.#constantViolations = list;
    }
    return this.#constantViolations;
  }

  get isValue(): boolean {
    return this.#semantic.raw.symbolVisibleIn(this.id, ReferenceSpace.Value);
  }

  get isType(): boolean {
    return this.#semantic.raw.symbolVisibleIn(this.id, ReferenceSpace.Type);
  }

  isVisibleIn(space: LookupSpace): boolean {
    return this.#semantic.raw.symbolVisibleIn(this.id, resolveLookupSpace(space));
  }
}
