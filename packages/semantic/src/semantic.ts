import { SemanticBuffer, decodeSemantic } from "@swc-next/protocol/semantic";
import type { Node } from "@swc-next/types";

import { Binding } from "./binding.js";
import { Declaration } from "./declaration.js";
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
 * High-level, lazy semantic view over a binary SWC Next semantic buffer.
 *
 * Wrapper objects (`Scope`, `Binding`, `Declaration`, `Reference`) are created
 * on first access and cached per ID.
 */
export class Semantic<TNode = Node> {
  readonly raw: SemanticBuffer;
  readonly #resolver: SemanticNodeResolver<TNode> | undefined;

  readonly #scopes: (Scope<TNode> | undefined)[];
  readonly #bindings: (Binding<TNode> | undefined)[];
  readonly #declarations: (Declaration<TNode> | undefined)[];
  readonly #references: (Reference<TNode> | undefined)[];

  #globals: Set<string> | null = null;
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
    this.#declarations = new Array(this.raw.declarationCount);
    this.#references = new Array(this.raw.referenceCount);
  }

  get nodeCount(): number {
    return this.raw.nodeCount;
  }

  get scopeCount(): number {
    return this.raw.scopeCount;
  }

  get symbolCount(): number {
    return this.raw.symbolCount;
  }

  get declarationCount(): number {
    return this.raw.declarationCount;
  }

  get referenceCount(): number {
    return this.raw.referenceCount;
  }

  get rootScopeId(): number {
    return this.raw.rootScopeId;
  }

  get rootScope(): Scope<TNode> {
    return this.getScope(this.raw.rootScopeId);
  }

  getScope(scopeId: number): Scope<TNode> {
    if (scopeId < 0 || scopeId >= this.raw.scopeCount) {
      throw new RangeError(`scopeId out of range: ${scopeId}`);
    }
    let scope = this.#scopes[scopeId];
    if (scope === undefined) {
      scope = new Scope(this, scopeId);
      this.#scopes[scopeId] = scope;
    }
    return scope;
  }

  getBinding(symbolId: number): Binding<TNode> {
    if (symbolId < 0 || symbolId >= this.raw.symbolCount) {
      throw new RangeError(`symbolId out of range: ${symbolId}`);
    }
    let binding = this.#bindings[symbolId];
    if (binding === undefined) {
      binding = new Binding(this, symbolId);
      this.#bindings[symbolId] = binding;
    }
    return binding;
  }

  getDeclaration(declId: number): Declaration<TNode> {
    if (declId < 0 || declId >= this.raw.declarationCount) {
      throw new RangeError(`declarationId out of range: ${declId}`);
    }
    let decl = this.#declarations[declId];
    if (decl === undefined) {
      decl = new Declaration(this, declId);
      this.#declarations[declId] = decl;
    }
    return decl;
  }

  getReference(refId: number): Reference<TNode> {
    if (refId < 0 || refId >= this.raw.referenceCount) {
      throw new RangeError(`referenceId out of range: ${refId}`);
    }
    let ref = this.#references[refId];
    if (ref === undefined) {
      ref = new Reference(this, refId);
      this.#references[refId] = ref;
    }
    return ref;
  }

  getScopeOfNode(nodeOrId: number | TNode): Scope<TNode> | null {
    const nodeId = this.#resolveNodeId(nodeOrId);
    if (nodeId === -1) return null;
    const scopeId = this.raw.scopeOfNode(nodeId);
    return scopeId === -1 ? null : this.getScope(scopeId);
  }

  getBindingOfNode(nodeOrId: number | TNode): Binding<TNode> | null {
    const nodeId = this.#resolveNodeId(nodeOrId);
    if (nodeId === -1) return null;
    const symbolId = this.raw.symbolOfNode(nodeId);
    return symbolId === -1 ? null : this.getBinding(symbolId);
  }

  getReferenceOfNode(nodeOrId: number | TNode): Reference<TNode> | null {
    const nodeId = this.#resolveNodeId(nodeOrId);
    if (nodeId === -1) return null;
    const refId = this.raw.referenceOfNode(nodeId);
    return refId === -1 ? null : this.getReference(refId);
  }

  *scopes(): IterableIterator<Scope<TNode>> {
    for (let i = 0; i < this.raw.scopeCount; i++) {
      yield this.getScope(i);
    }
  }

  *bindings(): IterableIterator<Binding<TNode>> {
    for (let i = 0; i < this.raw.symbolCount; i++) {
      yield this.getBinding(i);
    }
  }

  *references(): IterableIterator<Reference<TNode>> {
    for (let i = 0; i < this.raw.referenceCount; i++) {
      yield this.getReference(i);
    }
  }

  /** Whether `name` appears as an unresolved global reference in this program. */
  hasGlobal(name: string): boolean {
    if (this.#globals === null) {
      this.#collectGlobals();
    }
    return this.#globals!.has(name);
  }

  /**
   * Generate a unique identifier name that does not collide with any binding,
   * unresolved global reference, or previously generated UID.
   */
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
    let counter = counters.get(base) ?? 0;
    let candidate: string;
    do {
      candidate = counter === 0 ? `_${base}` : `_${base}${counter}`;
      counter++;
    } while (used.has(candidate));

    counters.set(base, counter);
    used.add(candidate);
    return candidate;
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

  #resolveNodeId(nodeOrId: number | TNode): number {
    if (typeof nodeOrId === "number") return nodeOrId;
    const id = this.#resolver?.getNodeId?.(nodeOrId);
    return id === undefined ? -1 : id;
  }

  #collectGlobals(): void {
    const globals = new Set<string>();
    const raw = this.raw;
    const count = raw.referenceCount;
    for (let i = 0; i < count; i++) {
      if (raw.refSymbol(i) !== -1) continue;
      const name = this.resolveNodeName(raw.refNode(i));
      if (name !== undefined) {
        globals.add(name);
      }
    }
    this.#globals = globals;
  }

  #collectUsedNames(): void {
    if (this.#globals === null) {
      this.#collectGlobals();
    }
    const used = new Set<string>(this.#globals!);
    const raw = this.raw;
    const symCount = raw.symbolCount;
    for (let i = 0; i < symCount; i++) {
      const declId = raw.symbolPrimaryDeclaration(i);
      const name = this.resolveNodeName(raw.declNode(declId));
      if (name !== undefined) {
        used.add(name);
      }
    }
    this.#usedNames = used;
  }
}

/**
 * Create a high-level lazy {@link Semantic} view from a binary buffer or an
 * already-decoded {@link SemanticBuffer}.
 */
export function createSemantic<TNode = Node>(
  buffer: SemanticBuffer | ArrayBuffer | ArrayBufferView,
  options?: SemanticOptions<TNode>,
): Semantic<TNode> {
  return new Semantic(buffer, options);
}
