import { encodeSource } from "@swc-next/protocol/source";

/**
 * Shared symbol attaching lazy AST metadata to hydrated ESTree nodes.
 * Uses Symbol.for so @swc-next/walker can detect lazy ASTs without depending
 * on @swc-next/protocol.
 */
export const LAZY_NODE = Symbol.for("@swc-next/lazy-node");

export const EMPTY_IDS = Object.freeze([]);

export class LazyComment {
  constructor(source, start, end) {
    this._source = source;
    this._value = undefined;
    this.start = start;
    this.end = end;
  }

  get type() {
    return this._source.charCodeAt(this.start + 1) === 0x2a ? "Block" : "Line";
  }

  get value() {
    let v = this._value;
    if (v === undefined) {
      const s = this._source;
      const start = this.start;
      const first = s.charCodeAt(start);
      const isBlock = s.charCodeAt(start + 1) === 0x2a;
      const valueStart = start + (first === 0x3c ? 4 : first === 0x2d ? 3 : 2);
      const valueEnd = this.end - (isBlock ? 2 : 0);
      v = s.slice(valueStart, valueEnd);
      this._value = v;
    }
    return v;
  }

  toJSON() {
    return {
      type: this.type,
      value: this.value,
      start: this.start,
      end: this.end,
    };
  }
}

let initializing = false;

export function beginInit() {
  initializing = true;
}

export function endInit() {
  initializing = false;
}

export function markDirty(state, bit) {
  if (initializing) return;
  if (state._dirty === 0) {
    const ast = state._ast;
    ast.dirtyNodes.push(state);
    ast.dirtyCount++;
    let bits = ast.dirtyBits;
    if (bits === null) {
      bits = new Uint8Array((ast.nodeCount + 7) >> 3);
      ast.dirtyBits = bits;
    }
    const id = state._id;
    bits[id >> 3] |= 1 << (id & 7);
  }
  state._dirty |= bit;
  if (state._owner !== null) {
    markDirty(state._owner, 1);
  }
}

/**
 * Lightweight base class for all generated per-kind lazy ESTree node classes.
 * Stores internal metadata in fixed in-object slots so V8 allocates every node
 * in fast-mode without Object.defineProperties or secondary state objects.
 */
export class LazyNodeBase {
  constructor(ast, id, kind) {
    this._ast = ast;
    this._id = id;
    this._kind = kind;
    this._loaded = 0;
    this._dirty = 0;
    this._owner = null;
    this._f1 = 0;
    this._f2 = 0;
  }

  get [LAZY_NODE]() {
    return this;
  }

  get _node() {
    return this;
  }

  get start() {
    if ((this._loaded & 2) === 0) {
      const a = this._ast;
      this._f1 = a.i32[(a.spans + this._id * 8) >> 2];
      this._loaded |= 2;
    }
    return this._f1;
  }

  set start(v) {
    this._f1 = v;
    this._loaded |= 2;
    markDirty(this, 2);
  }

  get end() {
    if ((this._loaded & 4) === 0) {
      const a = this._ast;
      this._f2 = a.i32[((a.spans + this._id * 8) >> 2) + 1];
      this._loaded |= 4;
    }
    return this._f2;
  }

  set end(v) {
    this._f2 = v;
    this._loaded |= 4;
    markDirty(this, 4);
  }
}

/**
 * Lightweight dirty-tracking state for wrapper nodes whose ESTree projection
 * returns an inner pattern/identifier node (FormalParameter, TsIndexSignatureParameter).
 */
export class LazyWrapperState {
  constructor(ast, id, kind, node) {
    this._ast = ast;
    this._id = id;
    this._kind = kind;
    this._dirty = 0;
    this._owner = null;
    this._node = node;
  }
}

/**
 * Create a plain ESTree-compatible 2-field sub-object (e.g. TemplateElement.value
 * or RegExpLiteral.regex) whose property writes mark the owning node dirty.
 */
export function makeTrackedPair(ownerState, bit, k1, v1, k2, v2) {
  let a = v1;
  let b = v2;
  return {
    get [k1]() {
      return a;
    },
    set [k1](v) {
      a = v;
      markDirty(ownerState, bit);
    },
    get [k2]() {
      return b;
    },
    set [k2](v) {
      b = v;
      markDirty(ownerState, bit);
    },
  };
}

/**
 * Buffer-backed lazy AST container shared by all hydrated nodes from one parse.
 */
export class LazyAst {
  constructor(
    bytes,
    dv,
    i32,
    nodeCount,
    extraCount,
    stringPoolLength,
    sourceLength,
    programIndex,
    flags,
    spans,
    kinds,
    nodeFlags,
    payloads,
    extra,
    strings,
    source,
    sourceBytes,
    isTs,
    hydrate,
    nodeType,
    kindChildren,
    staticTypes,
    kindChildMask,
    kindListMask,
    kindFieldBits,
    kindChildKinds,
    dynamicTypes,
  ) {
    this.bytes = bytes;
    this.dv = dv;
    this.i32 = i32;
    this.nodeCount = nodeCount;
    this.extraCount = extraCount;
    this.stringPoolLength = stringPoolLength;
    this.sourceLength = sourceLength;
    this.programIndex = programIndex;
    this.flags = flags;
    this.spans = spans;
    this.kinds = kinds;
    this.nodeFlags = nodeFlags;
    this.payloads = payloads;
    this.extra = extra;
    this.strings = strings;
    this.source = source;
    this.sourceBytes = sourceBytes;
    this.isTs = isTs;
    this._hydrateFn = hydrate;
    this._nodeTypeFn = nodeType;
    this.kindChildren = kindChildren;
    this.staticTypes = staticTypes;
    this.kindChildMask = kindChildMask;
    this.kindListMask = kindListMask;
    this.kindFieldBits = kindFieldBits;
    this.kindChildKinds = kindChildKinds;
    this.dynamicTypes = dynamicTypes;

    this.cache = new Array((nodeCount + 1023) >> 10);
    this.hydratedCount = 0;
    this.dirtyNodes = [];
    this.dirtyCount = 0;
    this.dirtyBits = null;
    this.typeOverrides = null;
    this.materializedLists = [];
  }

  getCached(index) {
    const chunk = this.cache[index >> 10];
    return chunk === undefined ? undefined : chunk[index & 1023];
  }

  setCached(index, obj) {
    const ci = index >> 10;
    let chunk = this.cache[ci];
    if (chunk === undefined) {
      chunk = new Array(1024);
      this.cache[ci] = chunk;
    }
    chunk[index & 1023] = obj;
  }

  hydrate(index, typeOverride) {
    return this._hydrateFn(this, index, typeOverride);
  }

  nodeType(index, typeOverride) {
    return this._nodeTypeFn(this, index, typeOverride);
  }

  getSourceBytes() {
    if (this.sourceBytes === undefined) {
      const scratch = encodeSource(this.source);
      const owned = new Uint8Array(scratch.byteLength);
      owned.set(scratch);
      this.sourceBytes = owned;
    }
    return this.sourceBytes;
  }

  trackList(state, list, origIds) {
    this.materializedLists.push({ state, list, origIds });
    return list;
  }

  /**
   * Diff only the JS arrays that were actually materialized by user code.
   * Untouched lists are never materialized and are guaranteed clean.
   */
  syncDirtyLists() {
    const lists = this.materializedLists;
    for (let i = 0; i < lists.length; i++) {
      const entry = lists[i];
      const state = entry.state;
      if (state._dirty !== 0) continue;
      const list = entry.list;
      const orig = entry.origIds;
      if (list.length !== orig.length) {
        markDirty(state, 1);
        continue;
      }
      for (let j = 0; j < list.length; j++) {
        const item = list[j];
        const expectedId = orig[j];
        if (item == null) {
          if (expectedId !== -1) {
            markDirty(state, 1);
            break;
          }
        } else {
          const itemState = item[LAZY_NODE];
          if (
            itemState === undefined ||
            itemState._ast !== this ||
            itemState._id !== expectedId
          ) {
            markDirty(state, 1);
            break;
          }
        }
      }
    }
  }
}
