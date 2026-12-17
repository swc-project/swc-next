import { ReferenceSpace } from "@swc-next/protocol/semantic";
import type { Identifier, Node } from "@swc-next/types";

import type { Binding } from "./binding.js";
import type { Semantic } from "./semantic.js";
import { type ScopeKindName, scopeKindName } from "./types.js";

/**
 * A lexical scope in the semantic model.
 */
export class Scope<TNode = Node> {
  readonly #semantic: Semantic<TNode>;
  readonly #id: number;
  #bindings: Map<string, Binding<TNode>> | null = null;

  /** @internal */
  constructor(semantic: Semantic<TNode>, id: number) {
    this.#semantic = semantic;
    this.#id = id;
  }

  /** Coarse lexical scope kind. */
  get kind(): ScopeKindName {
    return scopeKindName(this.#semantic.raw.scopeKind(this.#id));
  }

  /** AST node that created this scope. */
  get node(): TNode | undefined {
    return this.#semantic.resolveNode(this.#semantic.raw.scopeNode(this.#id));
  }

  /** Enclosing parent scope, or `null` at the root. */
  get parent(): Scope<TNode> | null {
    const parent = this.#semantic.raw.scopeParent(this.#id);
    return parent === -1 ? null : this.#semantic.getScope(parent);
  }

  /** Value-space bindings declared directly in this scope (lazily built). */
  get bindings(): ReadonlyMap<string, Binding<TNode>> {
    if (this.#bindings === null) {
      const raw = this.#semantic.raw;
      const symbolIds = raw.scopeSymbols(this.#id);
      const map = new Map<string, Binding<TNode>>();
      for (let i = 0; i < symbolIds.length; i++) {
        const symId = symbolIds[i];
        if (!raw.symbolVisibleIn(symId, ReferenceSpace.Value)) continue;
        const binding = this.#semantic.getBinding(symId);
        const name = binding.name;
        if (name.length > 0 && !map.has(name)) {
          map.set(name, binding);
        }
      }
      this.#bindings = map;
    }
    return this.#bindings;
  }

  /** Look up a value-space binding declared directly in this scope. */
  getOwnBinding(name: string): Binding<TNode> | null {
    return this.bindings.get(name) ?? null;
  }

  /** Whether this scope directly declares a value-space binding named `name`. */
  hasOwnBinding(name: string): boolean {
    return this.bindings.has(name);
  }

  /**
   * Look up a value-space binding by walking up the lexical scope chain.
   * Respects `arguments` barriers at non-arrow functions and static blocks.
   */
  getBinding(name: string): Binding<TNode> | null {
    const stopAtArgumentsBarrier = name === "arguments";
    const raw = this.#semantic.raw;

    let current: Scope<TNode> | null = this;
    while (current !== null) {
      const binding = current.bindings.get(name);
      if (binding !== undefined) return binding;
      if (stopAtArgumentsBarrier && raw.isArgumentsBarrier(current.#id)) {
        return null;
      }
      current = current.parent;
    }
    return null;
  }

  /** Whether a value-space binding named `name` is visible from this scope. */
  hasBinding(name: string): boolean {
    return this.getBinding(name) !== null;
  }

  /** Generate a file-wide collision-free identifier name (does not mutate AST). */
  generateUid(name?: string): string {
    return this.#semantic.generateUid(name);
  }

  /** Generate an ESTree `Identifier` node with a unique name (does not mutate AST). */
  generateUidIdentifier(name?: string): Identifier {
    return this.#semantic.generateUidIdentifier(name);
  }
}
