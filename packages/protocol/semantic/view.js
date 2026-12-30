// Internal SWC Next transport; this API and format do not follow semver.
import { NODE_ID } from "../ast/decode-runtime.js";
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
  "type",      // Type (8)
  "enum",      // Enum (9)
  "namespace", // Namespace (10)
];

// Indexed by raw `ReferenceSpace` discriminant (see `constants.js`).
// Raw `Typeof` (3) targets value space in a type-only position (`isType === true`).
const REFERENCE_SPACE_NAMES = [
  "value",     // Value (0)
  "type",      // Type (1)
  "namespace", // Namespace (2)
  "value",     // Typeof (3)
  "any",       // Any (4)
];

const EMPTY_DECLARATIONS = Object.freeze([]);

// Indexed by 3-bit space mask: bit 0 = value, bit 1 = type, bit 2 = namespace.
const DECLARATION_SPACES = [
  Object.freeze([]),
  Object.freeze(["value"]),
  Object.freeze(["type"]),
  Object.freeze(["value", "type"]),
  Object.freeze(["namespace"]),
  Object.freeze(["value", "namespace"]),
  Object.freeze(["type", "namespace"]),
  Object.freeze(["value", "type", "namespace"]),
];

function scopeKindName(kind) {
  return SCOPE_KIND_NAMES[kind] ?? "block";
}

function bindingKindName(kind) {
  return BINDING_KIND_NAMES[kind] ?? "type";
}

function referenceSpaceName(space) {
  return REFERENCE_SPACE_NAMES[space] ?? "value";
}

function toIdentifierBase(name) {
  const sanitized = name
    .replace(/[^a-zA-Z0-9_$]/g, "_")
    .replace(/^[_0-9]+/, "");
  return sanitized.length > 0 ? sanitized : "temp";
}

class DeclarationView {
  #semantic;
  #id;

  constructor(semantic, id) {
    this.#semantic = semantic;
    this.#id = id;
  }

  get node() {
    return this.#semantic.nodesById[this.#semantic.raw.declNode(this.#id)];
  }

  get kind() {
    return bindingKindName(this.#semantic.raw.declKind(this.#id));
  }

  get spaces() {
    return DECLARATION_SPACES[this.#semantic.raw.declSpaceMask(this.#id)];
  }

  get isAmbient() {
    return this.#semantic.raw.isDeclAmbient(this.#id);
  }
}

class ReferenceView {
  #semantic;
  #id;

  constructor(semantic, id) {
    this.#semantic = semantic;
    this.#id = id;
  }

  get node() {
    return this.#semantic.nodesById[this.#semantic.raw.refNode(this.#id)];
  }

  get scope() {
    return this.#semantic.getScope(this.#semantic.raw.refScope(this.#id));
  }

  get binding() {
    const symId = this.#semantic.raw.refSymbol(this.#id);
    return symId === -1 ? null : this.#semantic.getBinding(symId);
  }

  get declarations() {
    const raw = this.#semantic.raw;
    const symId = raw.refSymbol(this.#id);
    if (symId === -1) return EMPTY_DECLARATIONS;
    const space = raw.refSpace(this.#id);
    if (!raw.isRedeclared(symId) || space === ReferenceSpace.Any) {
      return this.#semantic.getBinding(symId).declarations;
    }
    return this.#semantic.getRedeclaredSpaceDeclarations(symId, space);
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

  get space() {
    return referenceSpaceName(this.#semantic.raw.refSpace(this.#id));
  }
}

class BindingView {
  #semantic;
  #id;
  #declarations = null;
  #references = null;

  constructor(semantic, id) {
    this.#semantic = semantic;
    this.#id = id;
  }

  get name() {
    const raw = this.#semantic.raw;
    const declId = raw.symbolPrimaryDeclaration(this.#id);
    return this.#semantic.nodeNames[raw.declNode(declId)] ?? "";
  }

  get kind() {
    return bindingKindName(this.#semantic.raw.bindingKind(this.#id));
  }

  get node() {
    const nodeId = this.#semantic.raw.symbolDeclNode(this.#id);
    return nodeId === -1 ? undefined : this.#semantic.nodesById[nodeId];
  }

  get declarations() {
    if (this.#declarations === null) {
      const raw = this.#semantic.raw;
      const nodesById = this.#semantic.nodesById;
      if (!raw.isRedeclared(this.#id)) {
        const node = nodesById[raw.declNode(raw.symbolPrimaryDeclaration(this.#id))];
        this.#declarations = node !== undefined ? [node] : EMPTY_DECLARATIONS;
      } else {
        const declIds = raw.symbolAllDeclarations(this.#id);
        const list = [];
        for (let i = 0; i < declIds.length; i++) {
          const node = nodesById[raw.declNode(declIds[i])];
          if (node !== undefined) list.push(node);
        }
        this.#declarations = list;
      }
    }
    return this.#declarations;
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

  get isNamespace() {
    return this.#semantic.raw.symbolVisibleIn(this.#id, ReferenceSpace.Namespace);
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
    return this.#semantic.nodesById[this.#semantic.raw.scopeNode(this.#id)];
  }

  get parent() {
    const parent = this.#semantic.raw.scopeParent(this.#id);
    return parent === -1 ? null : this.#semantic.getScope(parent);
  }

  get root() {
    return this.#semantic.rootScope;
  }

  get bindings() {
    if (this.#bindings === null) {
      const raw = this.#semantic.raw;
      const nodeNames = this.#semantic.nodeNames;
      const symbolIds = raw.scopeSymbols(this.#id);
      const map = new Map();
      for (let i = 0; i < symbolIds.length; i++) {
        const symId = symbolIds[i];
        if (!raw.symbolVisibleIn(symId, ReferenceSpace.Value)) continue;
        const name = nodeNames[raw.declNode(raw.symbolPrimaryDeclaration(symId))];
        if (name !== undefined && !map.has(name)) {
          map.set(name, this.#semantic.getBinding(symId));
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
  #scopes = null;
  #bindings = null;
  #declarations = null;
  #references = null;
  #redeclaredSpaceDecls = null;
  #scopesFilled = false;
  #bindingsFilled = false;
  #referencesFilled = false;
  #visibleScopes = null;
  #usedNames = null;
  #uidCounters = null;

  constructor(buffer, trackParents = true) {
    this.raw = buffer instanceof SemanticBuffer ? buffer : decodeSemantic(buffer);
    const nodeCount = this.raw.nodeCount;
    this.nodesById = new Array(nodeCount);
    this.parentIds = trackParents ? new Int32Array(nodeCount).fill(-1) : null;
    this.nodeNames = new Array(nodeCount);
  }

  get rootScope() {
    return this.getScope(this.raw.rootScopeId);
  }

  get scopes() {
    const raw = this.raw;
    if (raw.hideEmptyGlobal) {
      if (this.#visibleScopes === null) {
        let scopes = this.#scopes;
        const total = raw.scopeCount;
        const count = total - 1;
        const list = new Array(count);
        if (scopes === null) {
          scopes = new Array(total);
          for (let i = 0; i < count; i++) {
            const scope = new ScopeView(this, i + 1);
            scopes[i + 1] = scope;
            list[i] = scope;
          }
          this.#scopes = scopes;
        } else {
          for (let i = 0; i < count; i++) {
            let scope = scopes[i + 1];
            if (scope === undefined) {
              scope = new ScopeView(this, i + 1);
              scopes[i + 1] = scope;
            }
            list[i] = scope;
          }
        }
        this.#scopesFilled = true;
        this.#visibleScopes = list;
      }
      return this.#visibleScopes;
    }

    let list = this.#scopes;
    if (list === null) {
      const count = raw.scopeCount;
      list = new Array(count);
      for (let i = 0; i < count; i++) {
        list[i] = new ScopeView(this, i);
      }
      this.#scopes = list;
      this.#scopesFilled = true;
    } else if (!this.#scopesFilled) {
      const count = raw.scopeCount;
      for (let i = 0; i < count; i++) {
        if (list[i] === undefined) list[i] = new ScopeView(this, i);
      }
      this.#scopesFilled = true;
    }
    return list;
  }

  get bindings() {
    let list = this.#bindings;
    if (list === null) {
      const count = this.raw.symbolCount;
      list = new Array(count);
      for (let i = 0; i < count; i++) {
        list[i] = new BindingView(this, i);
      }
      this.#bindings = list;
      this.#bindingsFilled = true;
    } else if (!this.#bindingsFilled) {
      const count = this.raw.symbolCount;
      for (let i = 0; i < count; i++) {
        if (list[i] === undefined) list[i] = new BindingView(this, i);
      }
      this.#bindingsFilled = true;
    }
    return list;
  }

  get references() {
    let list = this.#references;
    if (list === null) {
      const count = this.raw.referenceCount;
      list = new Array(count);
      for (let i = 0; i < count; i++) {
        list[i] = new ReferenceView(this, i);
      }
      this.#references = list;
      this.#referencesFilled = true;
    } else if (!this.#referencesFilled) {
      const count = this.raw.referenceCount;
      for (let i = 0; i < count; i++) {
        if (list[i] === undefined) list[i] = new ReferenceView(this, i);
      }
      this.#referencesFilled = true;
    }
    return list;
  }

  #idOf(node) {
    if (node === null || typeof node !== "object") return -1;
    const id = node[NODE_ID];
    return id !== undefined && this.nodesById[id] === node ? id : -1;
  }

  parentOf(node) {
    const parentIds = this.parentIds;
    if (parentIds === null) return null;
    const nodeId = this.#idOf(node);
    if (nodeId === -1) return null;
    const parentId = parentIds[nodeId];
    return parentId === -1 ? null : (this.nodesById[parentId] ?? null);
  }

  scopeOf(node) {
    return this.ownScopeOf(node);
  }

  ownScopeOf(node) {
    const nodeId = this.#idOf(node);
    if (nodeId === -1) return null;
    const scopeId = this.raw.scopeOfNode(nodeId);
    return scopeId === -1 ? null : this.getScope(scopeId);
  }

  bindingOf(node) {
    const nodeId = this.#idOf(node);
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

  declarationOf(node) {
    const nodeId = this.#idOf(node);
    if (nodeId === -1) return null;
    const declId = this.raw.declarationOfNode(nodeId);
    return declId === -1 ? null : this.getDeclaration(declId);
  }

  referenceOf(node) {
    const nodeId = this.#idOf(node);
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
    let scopes = this.#scopes;
    if (scopes === null) {
      scopes = new Array(this.raw.scopeCount);
      this.#scopes = scopes;
    }
    let scope = scopes[scopeId];
    if (scope === undefined) {
      scope = new ScopeView(this, scopeId);
      scopes[scopeId] = scope;
    }
    return scope;
  }

  getBinding(symbolId) {
    let bindings = this.#bindings;
    if (bindings === null) {
      bindings = new Array(this.raw.symbolCount);
      this.#bindings = bindings;
    }
    let binding = bindings[symbolId];
    if (binding === undefined) {
      binding = new BindingView(this, symbolId);
      bindings[symbolId] = binding;
    }
    return binding;
  }

  getDeclaration(declId) {
    let declarations = this.#declarations;
    if (declarations === null) {
      declarations = new Array(this.raw.declarationCount);
      this.#declarations = declarations;
    }
    let decl = declarations[declId];
    if (decl === undefined) {
      decl = new DeclarationView(this, declId);
      declarations[declId] = decl;
    }
    return decl;
  }

  getRedeclaredSpaceDeclarations(symbolId, space) {
    let cache = this.#redeclaredSpaceDecls;
    if (cache === null) {
      cache = new Map();
      this.#redeclaredSpaceDecls = cache;
    }
    const key = symbolId * 4 + space;
    let list = cache.get(key);
    if (list === undefined) {
      const raw = this.raw;
      const nodesById = this.nodesById;
      const declIds = raw.symbolAllDeclarations(symbolId);
      list = [];
      for (let i = 0; i < declIds.length; i++) {
        const declId = declIds[i];
        if (!raw.declVisibleIn(declId, space)) continue;
        const node = nodesById[raw.declNode(declId)];
        if (node !== undefined) list.push(node);
      }
      cache.set(key, list);
    }
    return list;
  }

  getReference(refId) {
    let references = this.#references;
    if (references === null) {
      references = new Array(this.raw.referenceCount);
      this.#references = references;
    }
    let ref = references[refId];
    if (ref === undefined) {
      ref = new ReferenceView(this, refId);
      references[refId] = ref;
    }
    return ref;
  }

  #collectUsedNames() {
    const used = new Set();
    const raw = this.raw;
    const nodeNames = this.nodeNames;

    const declCount = raw.declarationCount;
    for (let i = 0; i < declCount; i++) {
      const name = nodeNames[raw.declNode(i)];
      if (name !== undefined) used.add(name);
    }

    const refCount = raw.referenceCount;
    for (let i = 0; i < refCount; i++) {
      const name = nodeNames[raw.refNode(i)];
      if (name !== undefined) used.add(name);
    }

    this.#usedNames = used;
  }
}

export function createSemantic(buffer, trackParents = true) {
  return new SemanticView(buffer, trackParents);
}
