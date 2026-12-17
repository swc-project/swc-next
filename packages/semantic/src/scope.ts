import { ReferenceSpace, type ScopeKindValue } from "@swc-next/protocol/semantic";
import type { Node } from "@swc-next/types";

import type { Binding } from "./binding.js";
import type { Semantic } from "./semantic.js";
import {
  type LookupSpace,
  type ScopeKindName,
  resolveLookupSpace,
  scopeKindName,
} from "./types.js";

/**
 * A lexical scope or TypeScript lookup view in the semantic model.
 */
export class Scope<TNode = Node> {
  readonly id: number;
  readonly #semantic: Semantic<TNode>;
  #ownBindings: readonly Binding<TNode>[] | null = null;
  #bindingsByName: Map<string, Binding<TNode>> | null = null;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.id = id;
  }

  get nodeId(): number {
    return this.#semantic.raw.scopeNode(this.id);
  }

  get node(): TNode | undefined {
    return this.#semantic.resolveNode(this.nodeId);
  }

  get parentId(): number | null {
    const parent = this.#semantic.raw.scopeParent(this.id);
    return parent === -1 ? null : parent;
  }

  get parent(): Scope<TNode> | null {
    const parent = this.#semantic.raw.scopeParent(this.id);
    return parent === -1 ? null : this.#semantic.getScope(parent);
  }

  get rawKind(): ScopeKindValue {
    return this.#semantic.raw.scopeKind(this.id);
  }

  get kind(): ScopeKindName {
    return scopeKindName(this.rawKind);
  }

  get flags(): number {
    return this.#semantic.raw.scopeFlags(this.id);
  }

  get isStrict(): boolean {
    return this.#semantic.raw.isStrictScope(this.id);
  }

  get isArgumentsBarrier(): boolean {
    return this.#semantic.raw.isArgumentsBarrier(this.id);
  }

  /**
   * Every binding declared in this scope, including internal names shadowed by
   * a same-named type parameter (e.g. `function Foo<Foo>() {}`).
   */
  get ownBindings(): readonly Binding<TNode>[] {
    if (this.#ownBindings === null) {
      const symbolIds = this.#semantic.raw.scopeSymbols(this.id);
      const list: Binding<TNode>[] = new Array(symbolIds.length);
      for (let i = 0; i < symbolIds.length; i++) {
        list[i] = this.#semantic.getBinding(symbolIds[i]);
      }
      this.#ownBindings = list;
    }
    return this.#ownBindings;
  }

  /**
   * Lazily built name-to-binding map for bindings declared directly in this
   * scope. When two distinct symbols share a name in different spaces (e.g. a
   * function expression's internal name and a same-named type parameter), use
   * {@link getOwnBinding} with an explicit `space` or inspect {@link ownBindings}.
   */
  get bindings(): ReadonlyMap<string, Binding<TNode>> {
    if (this.#bindingsByName === null) {
      const map = new Map<string, Binding<TNode>>();
      const own = this.ownBindings;
      for (let i = 0; i < own.length; i++) {
        const binding = own[i];
        const name = binding.name;
        if (name !== undefined && !map.has(name)) {
          map.set(name, binding);
        }
      }
      this.#bindingsByName = map;
    }
    return this.#bindingsByName;
  }

  /** Look up a binding declared directly in this scope by name. */
  getOwnBinding(name: string, space?: LookupSpace): Binding<TNode> | null {
    const resolvedSpace = resolveLookupSpace(space);
    if (resolvedSpace === ReferenceSpace.Any) {
      return this.bindings.get(name) ?? null;
    }
    const raw = this.#semantic.raw;
    const fast = this.bindings.get(name);
    if (fast !== undefined && raw.symbolVisibleIn(fast.id, resolvedSpace)) {
      return fast;
    }
    // Fallback for scopes where two symbols share a name across spaces.
    const own = this.ownBindings;
    for (let i = 0; i < own.length; i++) {
      const binding = own[i];
      if (binding.name === name && raw.symbolVisibleIn(binding.id, resolvedSpace)) {
        return binding;
      }
    }
    return null;
  }

  hasOwnBinding(name: string, space?: LookupSpace): boolean {
    return this.getOwnBinding(name, space) !== null;
  }

  /**
   * Resolve a binding by name walking up the lexical scope chain.
   *
   * Respects `arguments` barriers when searching in `value` or `typeof` space.
   */
  getBinding(name: string, space?: LookupSpace): Binding<TNode> | null {
    const resolvedSpace = resolveLookupSpace(space);
    const stopAtArgumentsBarrier =
      name === "arguments" &&
      (resolvedSpace === ReferenceSpace.Value || resolvedSpace === ReferenceSpace.Typeof);

    let current: Scope<TNode> | null = this;
    while (current !== null) {
      const binding = current.getOwnBinding(name, resolvedSpace);
      if (binding !== null) return binding;
      if (stopAtArgumentsBarrier && current.isArgumentsBarrier) {
        return null;
      }
      current = current.parent;
    }
    return null;
  }

  hasBinding(name: string, space?: LookupSpace): boolean {
    return this.getBinding(name, space) !== null;
  }

  /** Whether `name` is referenced as an unresolved global in this program. */
  hasGlobal(name: string): boolean {
    return this.#semantic.hasGlobal(name);
  }

  /**
   * Generate a unique identifier name that does not collide with any binding,
   * unresolved global reference, or previously generated UID in this semantic
   * model.
   */
  generateUid(name?: string): string {
    return this.#semantic.generateUid(name);
  }
}
