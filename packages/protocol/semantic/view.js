// Internal SWC Next transport; this API and format do not follow semver.
import { ReferenceSpace } from "./constants.js";
import { SemanticBuffer, decodeSemantic } from "./decode.js";

// Indexed by raw `ScopeKind` discriminant (see `constants.js`).
const SCOPE_KIND_NAMES = [
  "global",      // Global (0)
  "module",      // Module (1)
  "function",    // Function (2)
  "block",       // Block (3)
  "with",        // With (4)
  "class",       // Class (5)
  "block",       // ClassDecorator (6)
  "staticBlock", // StaticBlock (7)
  "tsModule",    // TsModule (8)
  "block",       // TsTypeParameters (9)
  "block",       // TsSignatureReturn (10)
  "block",       // TsSignatureParameter (11)
  "block",       // TsConditionalExtends (12)
  "block",       // TsInferConstraint (13)
  "function",    // FunctionBody (14)
];

// Indexed by `BindingKind` enum value (see `constants.js`).
const BINDING_KIND_NAMES = [
  "var",      // Var (0)
  "let",      // Let (1)
  "const",    // Const (2)
  "param",    // Param (3)
  "catch",    // Catch (4)
  "function", // Function (5)
  "class",    // Class (6)
  "import",   // Import (7)
  "type",     // Type (8)
  "const",    // Enum (9)
  "var",      // Namespace (10)
];

function scopeKindName(kind) {
  return SCOPE_KIND_NAMES[kind] ?? "block";
}

function bindingKindName(kind) {
  return BINDING_KIND_NAMES[kind] ?? "type";
}

function toIdentifierBase(name) {
  const sanitized = name
    .replace(/[^a-zA-Z0-9_$]/g, "_")
    .replace(/^_+/, "")
    .replace(/^[0-9]+/, "");
  return sanitized.length > 0 ? sanitized : "temp";
}

class ReferenceView {
  #semantic;
  #id;

  constructor(semantic, id) {
    this.#semantic = semantic;
    this.#id = id;
  }

  get node() {
    return this.#semantic.resolveNode(this.#semantic.raw.refNode(this.#id));
  }

  get scope() {
    return this.#semantic.getScope(this.#semantic.raw.refScope(this.#id));
  }

  get isRead() {
    return this.#semantic.raw.isRefRead(this.#id);
  }

  get isWrite() {
    return this.#semantic.raw.isRefWrite(this.#id);
  }

  get isType() {
    return this.#semantic.raw.isTypeRef(this.#id);
  }
}

class BindingView {
  #semantic;
  #id;
  #references = null;

  constructor(semantic, id) {
    this.#semantic = semantic;
    this.#id = id;
  }

  get name() {
    const raw = this.#semantic.raw;
    const declId = raw.symbolPrimaryDeclaration(this.#id);
    return this.#semantic.resolveNodeName(raw.declNode(declId)) ?? "";
  }

  get kind() {
    return bindingKindName(this.#semantic.raw.bindingKind(this.#id));
  }

  get node() {
    const nodeId = this.#semantic.raw.symbolDeclNode(this.#id);
    return nodeId === -1 ? undefined : this.#semantic.resolveNode(nodeId);
  }

  get scope() {
    return this.#semantic.getScope(this.#semantic.raw.symbolScope(this.#id));
  }

  get references() {
    if (this.#references === null) {
      const raw = this.#semantic.raw;
      const count = raw.symbolUseCount(this.#id);
      const list = new Array(count);
      for (let i = 0; i < count; i++) {
        list[i] = this.#semantic.getReference(raw.symbolUseAt(this.#id, i));
      }
      this.#references = list;
    }
    return this.#references;
  }

  get isReferenced() {
    return this.#semantic.raw.symbolUseCount(this.#id) > 0;
  }

  get isConstant() {
    return this.#semantic.raw.isConstantBinding(this.#id);
  }

  get isValue() {
    return this.#semantic.raw.symbolVisibleIn(this.#id, ReferenceSpace.Value);
  }

  get isType() {
    return this.#semantic.raw.symbolVisibleIn(this.#id, ReferenceSpace.Type);
  }
}

class ScopeView {
  #semantic;
  #id;
  #bindings = null;

  constructor(semantic, id) {
    this.#semantic = semantic;
    this.#id = id;
  }

  get kind() {
    return scopeKindName(this.#semantic.raw.scopeKind(this.#id));
  }

  get node() {
    return this.#semantic.resolveNode(this.#semantic.raw.scopeNode(this.#id));
  }

  get parent() {
    const parent = this.#semantic.raw.scopeParent(this.#id);
    return parent === -1 ? null : this.#semantic.getScope(parent);
  }

  get bindings() {
    if (this.#bindings === null) {
      const raw = this.#semantic.raw;
      const symbolIds = raw.scopeSymbols(this.#id);
      const map = new Map();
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

  getOwnBinding(name) {
    return this.bindings.get(name) ?? null;
  }

  hasOwnBinding(name) {
    return this.bindings.has(name);
  }

  getBinding(name) {
    const stopAtArgumentsBarrier = name === "arguments";
    const raw = this.#semantic.raw;

    let current = this;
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

  hasBinding(name) {
    return this.getBinding(name) !== null;
  }

  generateUid(name) {
    return this.#semantic.generateUid(name);
  }

  generateUidIdentifier(name) {
    return this.#semantic.generateUidIdentifier(name);
  }
}

export class SemanticView {
  #resolver;
  #scopes;
  #bindings;
  #references;
  #usedNames = null;
  #uidCounters = null;

  constructor(buffer, options) {
    this.raw = buffer instanceof SemanticBuffer ? buffer : decodeSemantic(buffer);
    this.#resolver = options?.resolver;
    this.#scopes = new Array(this.raw.scopeCount);
    this.#bindings = new Array(this.raw.symbolCount);
    this.#references = new Array(this.raw.referenceCount);
  }

  get rootScope() {
    return this.getScope(this.raw.rootScopeId);
  }

  ownScopeOf(node) {
    const nodeId = this.#resolveNodeId(node);
    if (nodeId === -1) return null;
    const scopeId = this.raw.scopeOfNode(nodeId);
    return scopeId === -1 ? null : this.getScope(scopeId);
  }

  bindingOf(node) {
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

  referenceOf(node) {
    const nodeId = this.#resolveNodeId(node);
    if (nodeId === -1) return null;
    const refId = this.raw.referenceOfNode(nodeId);
    return refId === -1 ? null : this.getReference(refId);
  }

  generateUid(name = "temp") {
    if (this.#usedNames === null) {
      this.#collectUsedNames();
    }
    const used = this.#usedNames;
    let counters = this.#uidCounters;
    if (counters === null) {
      counters = new Map();
      this.#uidCounters = counters;
    }

    const base = toIdentifierBase(name);
    let counter = counters.get(base) ?? 1;
    let candidate;
    do {
      candidate = counter === 1 ? `_${base}` : `_${base}${counter}`;
      counter++;
    } while (used.has(candidate));

    counters.set(base, counter);
    used.add(candidate);
    return candidate;
  }

  generateUidIdentifier(name = "temp") {
    return {
      type: "Identifier",
      name: this.generateUid(name),
    };
  }

  getScope(scopeId) {
    let scope = this.#scopes[scopeId];
    if (scope === undefined) {
      scope = new ScopeView(this, scopeId);
      this.#scopes[scopeId] = scope;
    }
    return scope;
  }

  getBinding(symbolId) {
    let binding = this.#bindings[symbolId];
    if (binding === undefined) {
      binding = new BindingView(this, symbolId);
      this.#bindings[symbolId] = binding;
    }
    return binding;
  }

  getReference(refId) {
    let ref = this.#references[refId];
    if (ref === undefined) {
      ref = new ReferenceView(this, refId);
      this.#references[refId] = ref;
    }
    return ref;
  }

  resolveNode(nodeId) {
    return this.#resolver?.getNode?.(nodeId);
  }

  resolveNodeName(nodeId) {
    const resolver = this.#resolver;
    if (resolver === undefined) return undefined;
    if (resolver.getNodeName !== undefined) {
      return resolver.getNodeName(nodeId);
    }
    const node = resolver.getNode?.(nodeId);
    if (node !== null && typeof node === "object" && typeof node.name === "string") {
      return node.name;
    }
    return undefined;
  }

  #resolveNodeId(node) {
    const id = this.#resolver?.getNodeId?.(node);
    return id === undefined ? -1 : id;
  }

  #collectUsedNames() {
    const used = new Set();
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

export function createSemantic(buffer, options) {
  return new SemanticView(buffer, options);
}
