import { SemanticBuffer, decodeSemantic } from "@swc-next/protocol/semantic";
import type { Identifier, Node } from "@swc-next/types";

import { Binding } from "./binding.js";
import { Reference } from "./reference.js";
import { Scope } from "./scope.js";
import type { SemanticNodeResolver, SemanticOptions } from "./types.js";

function toIdentifierBase(name: string): string {
  const sanitized = name
    .replace(/[^a-zA-Z0-9_$]/g, "_")
    .replace(/^_+/, "")
    .replace(/^[0-9]+/, "");
  return sanitized.length > 0 ? sanitized : "temp";
}

/**
 * Lazy, read-only semantic snapshot over a binary SWC Next semantic buffer.
 */
export class Semantic<TNode = Node> {
  /** @internal */
  readonly raw: SemanticBuffer;
  readonly #resolver: SemanticNodeResolver<TNode> | undefined;

  readonly #scopes: (Scope<TNode> | undefined)[];
  readonly #bindings: (Binding<TNode> | undefined)[];
  readonly #references: (Reference<TNode> | undefined)[];

  #usedNames: Set<string> | null = null;
  #uidCounters: Map<string, number> | null = null;

  constructor(
    buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
    options?: SemanticOptions<TNode>,
  ) {
    this.raw = buffer instanceof SemanticBuffer ? buffer : decodeSemantic(buffer);
    this.#resolver = options?.resolver;
    this.#scopes = new Array(this.raw.scopeCount);
    this.#bindings = new Array(this.raw.symbolCount);
    this.#references = new Array(this.raw.referenceCount);
  }

  get rootScope(): Scope<TNode> {
    return this.getScope(this.raw.rootScopeId);
  }

  /** Scope directly created by `node`, or `null`. */
  ownScopeOf(node: TNode): Scope<TNode> | null {
    const nodeId = this.#resolveNodeId(node);
    if (nodeId === -1) return null;
    const scopeId = this.raw.scopeOfNode(nodeId);
    return scopeId === -1 ? null : this.getScope(scopeId);
  }

  /**
   * Look up the `Binding` for a declaration `Identifier` or resolved reference
   * `Identifier` / `JSXIdentifier`. Returns `null` for unresolved globals,
   * property names, or newly created nodes.
   */
  bindingOf(node: TNode): Binding<TNode> | null {
    const nodeId = this.#resolveNodeId(node);
    if (nodeId === -1) return null;
    const symbolId = this.raw.symbolOfNode(nodeId);
    if (symbolId !== -1) return this.getBinding(symbolId);
    const refId = this.raw.referenceOfNode(nodeId);
    if (refId !== -1) {
      const target = this.raw.refSymbol(refId);
      return target === -1 ? null : this.getBinding(target);
    }
    return null;
  }

  /** Reference represented by `node`, or `null`. */
  referenceOf(node: TNode): Reference<TNode> | null {
    const nodeId = this.#resolveNodeId(node);
    if (nodeId === -1) return null;
    const refId = this.raw.referenceOfNode(nodeId);
    return refId === -1 ? null : this.getReference(refId);
  }

  /** Generate a file-wide collision-free identifier name. */
  generateUid(name = "temp"): string {
    if (this.#usedNames === null) {
      this.#collectUsedNames();
    }
    const used = this.#usedNames!;
    let counters = this.#uidCounters;
    if (counters === null) {
      counters = new Map();
      this.#uidCounters = counters;
    }

    const base = toIdentifierBase(name);
    let counter = counters.get(base) ?? 1;
    let candidate: string;
    do {
      candidate = counter === 1 ? `_${base}` : `_${base}${counter}`;
      counter++;
    } while (used.has(candidate));

    counters.set(base, counter);
    used.add(candidate);
    return candidate;
  }

  /** Generate an ESTree `Identifier` node with a unique name. */
  generateUidIdentifier(name = "temp"): Identifier {
    return {
      type: "Identifier",
      name: this.generateUid(name),
    } as Identifier;
  }

  /** @internal */
  getScope(scopeId: number): Scope<TNode> {
    let scope = this.#scopes[scopeId];
    if (scope === undefined) {
      scope = new Scope(this, scopeId);
      this.#scopes[scopeId] = scope;
    }
    return scope;
  }

  /** @internal */
  getBinding(symbolId: number): Binding<TNode> {
    let binding = this.#bindings[symbolId];
    if (binding === undefined) {
      binding = new Binding(this, symbolId);
      this.#bindings[symbolId] = binding;
    }
    return binding;
  }

  /** @internal */
  getReference(refId: number): Reference<TNode> {
    let ref = this.#references[refId];
    if (ref === undefined) {
      ref = new Reference(this, refId);
      this.#references[refId] = ref;
    }
    return ref;
  }

  /** @internal */
  resolveNode(nodeId: number): TNode | undefined {
    return this.#resolver?.getNode?.(nodeId);
  }

  /** @internal */
  resolveNodeName(nodeId: number): string | undefined {
    const resolver = this.#resolver;
    if (resolver === undefined) return undefined;
    if (resolver.getNodeName !== undefined) {
      return resolver.getNodeName(nodeId);
    }
    const node = resolver.getNode?.(nodeId);
    if (node !== null && typeof node === "object" && "name" in node) {
      const value = (node as { name?: unknown }).name;
      if (typeof value === "string") return value;
    }
    return undefined;
  }

  #resolveNodeId(node: TNode): number {
    const id = this.#resolver?.getNodeId?.(node);
    return id === undefined ? -1 : id;
  }

  #collectUsedNames(): void {
    const used = new Set<string>();
    const raw = this.raw;

    const declCount = raw.declarationCount;
    for (let i = 0; i < declCount; i++) {
      const name = this.resolveNodeName(raw.declNode(i));
      if (name !== undefined) used.add(name);
    }

    const refCount = raw.referenceCount;
    for (let i = 0; i < refCount; i++) {
      const name = this.resolveNodeName(raw.refNode(i));
      if (name !== undefined) used.add(name);
    }

    this.#usedNames = used;
  }
}

/**
 * Create a lazy {@link Semantic} view from a binary buffer or an
 * already-decoded {@link SemanticBuffer}.
 */
export function createSemantic<TNode = Node>(
  buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
  options?: SemanticOptions<TNode>,
): Semantic<TNode> {
  return new Semantic(buffer, options);
}
