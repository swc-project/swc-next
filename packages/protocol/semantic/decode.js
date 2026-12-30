// Internal SWC Next transport; this API and format do not follow semver.
import { NATIVE_LITTLE_ENDIAN } from "../ast/decode-runtime.js";
import {
  BindingKind,
  FORMAT_VERSION,
  HEADER_FLAG_HIDE_EMPTY_GLOBAL,
  HEADER_SIZE,
  HEADER_WORDS,
  NODE_SEMANTIC_PAYLOAD_MASK,
  NODE_SEMANTIC_TAG_REFERENCE,
  NODE_SEMANTIC_TAG_SCOPE,
  NODE_SEMANTIC_TAG_SHIFT,
  NODE_SEMANTIC_TAG_SYMBOL,
  REF_FLAG_READ,
  REF_FLAG_WRITE,
  REF_SPACE_SHIFT,
  ReferenceSpace,
  ScopeFlags,
  SymbolFlags,
  TS_SPACE_NAMESPACE,
  TS_SPACE_TYPE,
  TS_SPACE_TYPEOF,
  TS_SPACE_VALUE,
} from "./constants.js";

const SCOPE_WORDS = 3;
const DECLARATION_WORDS = 4;
const REFERENCE_WORDS = 4;
const USE_RANGE_WORDS = 2;
const TS_IMPORT_ALIAS_WORDS = 2;

const EMPTY_I32 = new Int32Array(0);
const EMPTY_U32 = new Uint32Array(0);

// 2-bit memoization states for `isConstantBinding`: 0 = unknown, 1 = false, 2 = true.
const CONST_UNKNOWN = 0;
const CONST_FALSE = 1;
const CONST_TRUE = 2;

function toLittleEndianU32(input) {
  let arrayBuffer;
  let byteOffset;
  let byteLength;

  if (input instanceof ArrayBuffer) {
    arrayBuffer = input;
    byteOffset = 0;
    byteLength = input.byteLength;
  } else if (ArrayBuffer.isView(input)) {
    arrayBuffer = input.buffer;
    byteOffset = input.byteOffset;
    byteLength = input.byteLength;
  } else {
    throw new TypeError("semantic buffer must be an ArrayBuffer or ArrayBufferView");
  }

  if (byteLength < HEADER_SIZE || (byteLength & 3) !== 0) {
    throw new RangeError(`invalid semantic buffer byte length: ${byteLength}`);
  }

  const wordCount = byteLength >>> 2;
  if (!NATIVE_LITTLE_ENDIAN) {
    const view = new DataView(arrayBuffer, byteOffset, byteLength);
    const words = new Uint32Array(wordCount);
    for (let i = 0; i < wordCount; i++) {
      words[i] = view.getUint32(i << 2, true);
    }
    return words;
  }

  if ((byteOffset & 3) === 0) {
    return new Uint32Array(arrayBuffer, byteOffset, wordCount);
  }

  const copy = new Uint8Array(byteLength);
  copy.set(new Uint8Array(arrayBuffer, byteOffset, byteLength));
  return new Uint32Array(copy.buffer);
}

/**
 * Derive a coarse `BindingKind` enum value from raw `SymbolFlags`.
 */
export function deriveBindingKind(flags) {
  if ((flags & SymbolFlags.PARAMETER) !== 0) return BindingKind.Param;
  if ((flags & SymbolFlags.CATCH_VAR) !== 0) return BindingKind.Catch;
  if ((flags & SymbolFlags.ANY_IMPORT) !== 0) return BindingKind.Import;
  if ((flags & SymbolFlags.CLASS) !== 0) return BindingKind.Class;
  if ((flags & SymbolFlags.FUNCTION) !== 0) return BindingKind.Function;
  if (
    (flags &
      (SymbolFlags.REGULAR_ENUM | SymbolFlags.CONST_ENUM | SymbolFlags.ENUM_MEMBER)) !==
    0
  ) {
    return BindingKind.Enum;
  }
  if ((flags & SymbolFlags.VALUE_MODULE) !== 0) return BindingKind.Namespace;
  if ((flags & SymbolFlags.BLOCK_SCOPED_VAR) !== 0) {
    return (flags & SymbolFlags.CONST_VAR) !== 0 ? BindingKind.Const : BindingKind.Let;
  }
  if ((flags & SymbolFlags.FUNCTION_SCOPED_VAR) !== 0) return BindingKind.Var;
  if ((flags & SymbolFlags.NAMESPACE_MODULE) !== 0) return BindingKind.Namespace;
  return BindingKind.Type;
}

/**
 * Visibility check based on `SymbolFlags` alone (without TS import-alias narrowing).
 */
export function flagsVisibleIn(flags, space) {
  switch (space) {
    case ReferenceSpace.Value:
      return (flags & (SymbolFlags.IMPORT | SymbolFlags.VALUE_SPACE)) !== 0;
    case ReferenceSpace.Typeof:
      return (flags & (SymbolFlags.ANY_IMPORT | SymbolFlags.VALUE_SPACE)) !== 0;
    case ReferenceSpace.Type:
      return (flags & (SymbolFlags.ANY_IMPORT | SymbolFlags.TYPE_SPACE)) !== 0;
    case ReferenceSpace.Namespace:
      return (flags & (SymbolFlags.ANY_IMPORT | SymbolFlags.NAMESPACE_SPACE)) !== 0;
    case ReferenceSpace.Any:
      return true;
    default:
      return false;
  }
}

function spaceMaskVisibleIn(mask, space) {
  switch (space) {
    case ReferenceSpace.Value:
      return (mask & TS_SPACE_VALUE) !== 0;
    case ReferenceSpace.Type:
      return (mask & TS_SPACE_TYPE) !== 0;
    case ReferenceSpace.Namespace:
      return (mask & TS_SPACE_NAMESPACE) !== 0;
    case ReferenceSpace.Typeof:
      return (mask & TS_SPACE_TYPEOF) !== 0;
    case ReferenceSpace.Any:
      return true;
    default:
      return false;
  }
}

function isAmbientFlags(flags) {
  return (
    (flags & SymbolFlags.AMBIENT) !== 0 ||
    ((flags & SymbolFlags.FUNCTION) !== 0 && (flags & SymbolFlags.FUNCTION_IMPLEMENTATION) === 0)
  );
}

/**
 * Decode a binary semantic transfer buffer into a zero-copy, lazy-query view.
 */
export function decodeSemantic(buffer) {
  const words = toLittleEndianU32(buffer);

  const versionAndFlags = words[0];
  const version = versionAndFlags & 0xffff;
  if (version !== FORMAT_VERSION) {
    throw new RangeError(
      `unsupported semantic buffer version ${version} (expected ${FORMAT_VERSION})`,
    );
  }
  const hideEmptyGlobal = (versionAndFlags & HEADER_FLAG_HIDE_EMPTY_GLOBAL) !== 0;

  const nodeCount = words[1];
  const scopeCount = words[2];
  const symbolCount = words[3];
  const declarationCount = words[4];
  const referenceCount = words[5];
  const useCount = words[6];
  const redeclaredWordCount = words[7];
  const tsImportAliasCount = words[8];
  const rootScopeId = words[9];

  const expectedWords =
    HEADER_WORDS +
    nodeCount +
    scopeCount * SCOPE_WORDS +
    symbolCount +
    symbolCount +
    declarationCount * DECLARATION_WORDS +
    referenceCount * REFERENCE_WORDS +
    useCount +
    symbolCount * USE_RANGE_WORDS +
    redeclaredWordCount +
    tsImportAliasCount * TS_IMPORT_ALIAS_WORDS;

  if (words.length !== expectedWords) {
    throw new RangeError(
      `semantic buffer length mismatch: got ${words.length} u32 words, expected ${expectedWords}`,
    );
  }

  let cursor = HEADER_WORDS;
  const nodeSemantic = words.subarray(cursor, (cursor += nodeCount));
  const scopes = words.subarray(cursor, (cursor += scopeCount * SCOPE_WORDS));
  const symbolFlags = words.subarray(cursor, (cursor += symbolCount));
  const symbolDeclarations = words.subarray(cursor, (cursor += symbolCount));
  const declarations = words.subarray(
    cursor,
    (cursor += declarationCount * DECLARATION_WORDS),
  );
  const references = words.subarray(
    cursor,
    (cursor += referenceCount * REFERENCE_WORDS),
  );
  const useIds = words.subarray(cursor, (cursor += useCount));
  const useRanges = words.subarray(cursor, (cursor += symbolCount * USE_RANGE_WORDS));
  const redeclared =
    redeclaredWordCount === 0
      ? EMPTY_U32
      : words.subarray(cursor, (cursor += redeclaredWordCount));
  const tsImportAliasSpaces =
    tsImportAliasCount === 0
      ? EMPTY_U32
      : words.subarray(cursor, (cursor += tsImportAliasCount * TS_IMPORT_ALIAS_WORDS));

  return new SemanticBuffer(
    version,
    hideEmptyGlobal,
    rootScopeId,
    nodeCount,
    scopeCount,
    symbolCount,
    declarationCount,
    referenceCount,
    useCount,
    tsImportAliasCount,
    nodeSemantic,
    scopes,
    symbolFlags,
    symbolDeclarations,
    declarations,
    references,
    useIds,
    useRanges,
    redeclared,
    tsImportAliasSpaces,
  );
}

/**
 * Low-level, zero-copy view over a decoded semantic binary buffer.
 *
 * All ID methods return `-1` for absent IDs to stay monomorphic on V8 Smis.
 */
export class SemanticBuffer {
  #scopeSymbolOffsets = null;
  #scopeSymbolIds = null;
  #redeclarations = null;
  #constantCache = null;

  constructor(
    version,
    hideEmptyGlobal,
    rootScopeId,
    nodeCount,
    scopeCount,
    symbolCount,
    declarationCount,
    referenceCount,
    useCount,
    tsImportAliasCount,
    nodeSemantic,
    scopes,
    symbolFlags,
    symbolDeclarations,
    declarations,
    references,
    useIds,
    useRanges,
    redeclared,
    tsImportAliasSpaces,
  ) {
    this.version = version;
    this.hideEmptyGlobal = hideEmptyGlobal;
    this.rootScopeId = rootScopeId;
    this.nodeCount = nodeCount;
    this.scopeCount = scopeCount;
    this.symbolCount = symbolCount;
    this.declarationCount = declarationCount;
    this.referenceCount = referenceCount;
    this.useCount = useCount;
    this.tsImportAliasCount = tsImportAliasCount;

    this.nodeSemantic = nodeSemantic;
    this.scopes = scopes;
    this.symbolFlags = symbolFlags;
    this.symbolDeclarations = symbolDeclarations;
    this.declarations = declarations;
    this.references = references;
    this.useIds = useIds;
    this.useRanges = useRanges;
    this.redeclared = redeclared;
    this.tsImportAliasSpaces = tsImportAliasSpaces;
  }

  // ====================== Node Semantic ======================

  nodeSemanticRaw(nodeId) {
    return nodeId >= 0 && nodeId < this.nodeCount ? this.nodeSemantic[nodeId] : 0;
  }

  symbolOfNode(nodeId) {
    const raw = this.nodeSemanticRaw(nodeId);
    return raw >>> NODE_SEMANTIC_TAG_SHIFT === NODE_SEMANTIC_TAG_SYMBOL
      ? raw & NODE_SEMANTIC_PAYLOAD_MASK
      : -1;
  }

  referenceOfNode(nodeId) {
    const raw = this.nodeSemanticRaw(nodeId);
    return raw >>> NODE_SEMANTIC_TAG_SHIFT === NODE_SEMANTIC_TAG_REFERENCE
      ? raw & NODE_SEMANTIC_PAYLOAD_MASK
      : -1;
  }

  scopeOfNode(nodeId) {
    const raw = this.nodeSemanticRaw(nodeId);
    return raw >>> NODE_SEMANTIC_TAG_SHIFT === NODE_SEMANTIC_TAG_SCOPE
      ? raw & NODE_SEMANTIC_PAYLOAD_MASK
      : -1;
  }

  // ====================== Scopes ======================

  scopeNode(scopeId) {
    return this.scopes[scopeId * SCOPE_WORDS];
  }

  scopeParent(scopeId) {
    if (scopeId === this.rootScopeId && this.hideEmptyGlobal) return -1;
    const raw = this.scopes[scopeId * SCOPE_WORDS + 1];
    return raw === 0 ? -1 : ~raw;
  }

  scopeKind(scopeId) {
    return this.scopes[scopeId * SCOPE_WORDS + 2] & 0xff;
  }

  scopeFlags(scopeId) {
    return (this.scopes[scopeId * SCOPE_WORDS + 2] >>> 8) & 0xff;
  }

  isArgumentsBarrier(scopeId) {
    return (this.scopeFlags(scopeId) & ScopeFlags.ARGUMENTS_BARRIER) !== 0;
  }

  isStrictScope(scopeId) {
    return (this.scopeFlags(scopeId) & ScopeFlags.STRICT) !== 0;
  }

  /**
   * Returns a slice of unique `SymbolId`s declared in `scopeId` (excluding UMD
   * global export aliases). Lazily builds a CSR index on first call.
   */
  scopeSymbols(scopeId) {
    if (this.#scopeSymbolOffsets === null) {
      this.#buildScopeSymbols();
    }
    const start = this.#scopeSymbolOffsets[scopeId];
    const end = this.#scopeSymbolOffsets[scopeId + 1];
    return start === end ? EMPTY_I32 : this.#scopeSymbolIds.subarray(start, end);
  }

  #buildScopeSymbols() {
    const scopeCount = this.scopeCount;
    const declCount = this.declarationCount;
    const declarations = this.declarations;

    const offsets = new Int32Array(scopeCount + 1);
    if (declCount === 0) {
      this.#scopeSymbolOffsets = offsets;
      this.#scopeSymbolIds = EMPTY_I32;
      return;
    }

    const counts = new Int32Array(scopeCount);
    for (let i = 0; i < declCount; i++) {
      const base = i * DECLARATION_WORDS;
      if ((declarations[base + 3] & SymbolFlags.UMD_EXPORT) !== 0) continue;
      counts[~declarations[base + 2]]++;
    }

    let total = 0;
    for (let s = 0; s < scopeCount; s++) {
      offsets[s] = total;
      total += counts[s];
    }
    offsets[scopeCount] = total;

    const rawIds = new Int32Array(total);
    const writeCursor = offsets.subarray(0, scopeCount).slice();
    let hasDuplicates = false;

    for (let i = 0; i < declCount; i++) {
      const base = i * DECLARATION_WORDS;
      if ((declarations[base + 3] & SymbolFlags.UMD_EXPORT) !== 0) continue;
      const symId = ~declarations[base + 1];
      const scopeId = ~declarations[base + 2];
      const start = offsets[scopeId];
      const end = writeCursor[scopeId];
      let dup = false;
      for (let j = start; j < end; j++) {
        if (rawIds[j] === symId) {
          dup = true;
          hasDuplicates = true;
          break;
        }
      }
      if (!dup) {
        rawIds[end] = symId;
        writeCursor[scopeId] = end + 1;
      }
    }

    if (!hasDuplicates) {
      this.#scopeSymbolOffsets = offsets;
      this.#scopeSymbolIds = rawIds;
      return;
    }

    // Compact out duplicate slots into a tight CSR array.
    let compactTotal = 0;
    for (let s = 0; s < scopeCount; s++) {
      compactTotal += writeCursor[s] - offsets[s];
    }
    const compactOffsets = new Int32Array(scopeCount + 1);
    const compactIds = new Int32Array(compactTotal);
    let out = 0;
    for (let s = 0; s < scopeCount; s++) {
      compactOffsets[s] = out;
      const start = offsets[s];
      const end = writeCursor[s];
      for (let j = start; j < end; j++) {
        compactIds[out++] = rawIds[j];
      }
    }
    compactOffsets[scopeCount] = out;
    this.#scopeSymbolOffsets = compactOffsets;
    this.#scopeSymbolIds = compactIds;
  }

  // ====================== Symbols & Declarations ======================

  symbolFlagsOf(symbolId) {
    return this.symbolFlags[symbolId];
  }

  symbolPrimaryDeclaration(symbolId) {
    return ~this.symbolDeclarations[symbolId];
  }

  declNode(declId) {
    return this.declarations[declId * DECLARATION_WORDS];
  }

  declSymbol(declId) {
    return ~this.declarations[declId * DECLARATION_WORDS + 1];
  }

  declScope(declId) {
    return ~this.declarations[declId * DECLARATION_WORDS + 2];
  }

  declFlags(declId) {
    return this.declarations[declId * DECLARATION_WORDS + 3];
  }

  declKind(declId) {
    return deriveBindingKind(this.declFlags(declId));
  }

  isDeclAmbient(declId) {
    return isAmbientFlags(this.declFlags(declId));
  }

  /**
   * Whether `declId` is visible in `space`, incorporating TS `import X = A.B`
   * target space narrowing.
   */
  declVisibleIn(declId, space) {
    const flags = this.declFlags(declId);
    if (this.tsImportAliasCount !== 0 && (flags & SymbolFlags.IMPORT_EQUALS) !== 0) {
      const mask = this.tsImportAliasSpaceMask(this.declSymbol(declId));
      if (mask !== -1) {
        return spaceMaskVisibleIn(mask, space);
      }
    }
    return flagsVisibleIn(flags, space);
  }

  /**
   * Returns a 3-bit space mask for `declId`: bit 0 = value, bit 1 = type, bit 2 = namespace.
   */
  declSpaceMask(declId) {
    const flags = this.declFlags(declId);
    if (this.tsImportAliasCount !== 0 && (flags & SymbolFlags.IMPORT_EQUALS) !== 0) {
      const mask = this.tsImportAliasSpaceMask(this.declSymbol(declId));
      if (mask !== -1) {
        return (
          ((mask & TS_SPACE_VALUE) !== 0 ? 1 : 0) |
          ((mask & TS_SPACE_TYPE) !== 0 ? 2 : 0) |
          ((mask & TS_SPACE_NAMESPACE) !== 0 ? 4 : 0)
        );
      }
    }
    return (
      ((flags & (SymbolFlags.IMPORT | SymbolFlags.VALUE_SPACE)) !== 0 ? 1 : 0) |
      ((flags & (SymbolFlags.ANY_IMPORT | SymbolFlags.TYPE_SPACE)) !== 0 ? 2 : 0) |
      ((flags & (SymbolFlags.ANY_IMPORT | SymbolFlags.NAMESPACE_SPACE)) !== 0 ? 4 : 0)
    );
  }

  declarationOfNode(nodeId) {
    const symbolId = this.symbolOfNode(nodeId);
    if (symbolId === -1) return -1;
    if (!this.isRedeclared(symbolId)) {
      const declId = this.symbolPrimaryDeclaration(symbolId);
      return this.declNode(declId) === nodeId ? declId : -1;
    }
    const decls = this.symbolAllDeclarations(symbolId);
    for (let i = 0; i < decls.length; i++) {
      if (this.declNode(decls[i]) === nodeId) {
        return decls[i];
      }
    }
    return -1;
  }

  /**
   * Returns the primary declaration's `NodeId` if that node still carries a
   * symbol identity in `node_semantic`, otherwise `-1`.
   */
  symbolDeclNode(symbolId) {
    const nodeId = this.declNode(this.symbolPrimaryDeclaration(symbolId));
    return this.symbolOfNode(nodeId) !== -1 ? nodeId : -1;
  }

  symbolScope(symbolId) {
    return this.declScope(this.symbolPrimaryDeclaration(symbolId));
  }

  bindingKind(symbolId) {
    return deriveBindingKind(this.symbolFlags[symbolId]);
  }

  isRedeclared(symbolId) {
    const redeclared = this.redeclared;
    if (redeclared.length === 0) return false;
    const word = symbolId >>> 5;
    return word < redeclared.length && (redeclared[word] & (1 << (symbolId & 31))) !== 0;
  }

  /**
   * Returns all `DeclarationId`s for `symbolId` in source order.
   */
  symbolAllDeclarations(symbolId) {
    if (!this.isRedeclared(symbolId)) {
      return [this.symbolPrimaryDeclaration(symbolId)];
    }
    if (this.#redeclarations === null) {
      this.#buildRedeclarations();
    }
    return this.#redeclarations.get(symbolId) ?? [this.symbolPrimaryDeclaration(symbolId)];
  }

  #buildRedeclarations() {
    const map = new Map();
    const declCount = this.declarationCount;
    const declarations = this.declarations;
    for (let declId = 0; declId < declCount; declId++) {
      const symId = ~declarations[declId * DECLARATION_WORDS + 1];
      if (!this.isRedeclared(symId)) continue;
      let list = map.get(symId);
      if (list === undefined) {
        list = [declId];
        map.set(symId, list);
      } else {
        list.push(declId);
      }
    }
    this.#redeclarations = map;
  }

  /**
   * Binary search the sparse sorted `ts_import_alias_spaces` table.
   * Returns the 4-bit space mask, or `-1` if `symbolId` has no narrowed mask.
   */
  tsImportAliasSpaceMask(symbolId) {
    const count = this.tsImportAliasCount;
    if (count === 0) return -1;
    const table = this.tsImportAliasSpaces;
    let lo = 0;
    let hi = count - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1;
      const id = table[mid * TS_IMPORT_ALIAS_WORDS];
      if (id === symbolId) {
        return table[mid * TS_IMPORT_ALIAS_WORDS + 1];
      }
      if (id < symbolId) {
        lo = mid + 1;
      } else {
        hi = mid - 1;
      }
    }
    return -1;
  }

  /**
   * Whether `symbolId` is visible in `space`, incorporating TS `import X = A.B`
   * target space narrowing.
   */
  symbolVisibleIn(symbolId, space) {
    const flags = this.symbolFlags[symbolId];
    if (this.tsImportAliasCount !== 0 && (flags & SymbolFlags.IMPORT_EQUALS) !== 0) {
      const mask = this.tsImportAliasSpaceMask(symbolId);
      if (mask !== -1) {
        return (
          spaceMaskVisibleIn(mask, space) ||
          ((flags & SymbolFlags.ENUM_MEMBER) !== 0 &&
            flagsVisibleIn(SymbolFlags.ENUM_MEMBER, space))
        );
      }
    }
    return flagsVisibleIn(flags, space);
  }

  /**
   * Whether `symbolId` has no write references and at most one runtime value
   * declaration (matching `Semantic` constant-binding rules). Lazily memoized.
   */
  isConstantBinding(symbolId) {
    let cache = this.#constantCache;
    if (cache === null) {
      cache = new Uint8Array((this.symbolCount + 3) >>> 2);
      this.#constantCache = cache;
    }
    const byteIndex = symbolId >>> 2;
    const shift = (symbolId & 3) << 1;
    const cached = (cache[byteIndex] >>> shift) & 3;
    if (cached !== CONST_UNKNOWN) {
      return cached === CONST_TRUE;
    }

    const result = this.#computeIsConstantBinding(symbolId);
    cache[byteIndex] |= (result ? CONST_TRUE : CONST_FALSE) << shift;
    return result;
  }

  #computeIsConstantBinding(symbolId) {
    const rangeBase = symbolId * USE_RANGE_WORDS;
    const start = this.useRanges[rangeBase];
    const len = this.useRanges[rangeBase + 1];
    const useIds = this.useIds;
    const references = this.references;

    for (let i = 0; i < len; i++) {
      const refId = ~useIds[start + i];
      if ((references[refId * REFERENCE_WORDS + 3] & REF_FLAG_WRITE) !== 0) {
        return false;
      }
    }

    if (!this.isRedeclared(symbolId)) {
      return true;
    }

    const decls = this.symbolAllDeclarations(symbolId);
    let runtimeValueDecls = 0;
    for (let i = 0; i < decls.length; i++) {
      const flags = this.declFlags(decls[i]);
      if ((flags & SymbolFlags.VALUE_SPACE) === 0 || isAmbientFlags(flags)) {
        continue;
      }
      runtimeValueDecls++;
      if (runtimeValueDecls > 1) {
        return false;
      }
    }
    return true;
  }

  // ====================== References & Uses ======================

  refNode(refId) {
    return this.references[refId * REFERENCE_WORDS];
  }

  refSymbol(refId) {
    const raw = this.references[refId * REFERENCE_WORDS + 1];
    return raw === 0 ? -1 : ~raw;
  }

  refScope(refId) {
    return ~this.references[refId * REFERENCE_WORDS + 2];
  }

  refFlags(refId) {
    return this.references[refId * REFERENCE_WORDS + 3];
  }

  isRefRead(refId) {
    return (this.references[refId * REFERENCE_WORDS + 3] & REF_FLAG_READ) !== 0;
  }

  isRefWrite(refId) {
    return (this.references[refId * REFERENCE_WORDS + 3] & REF_FLAG_WRITE) !== 0;
  }

  refSpace(refId) {
    return (this.references[refId * REFERENCE_WORDS + 3] >>> REF_SPACE_SHIFT) & 0xff;
  }

  isTypeRef(refId) {
    const flags = this.references[refId * REFERENCE_WORDS + 3];
    const space = (flags >>> REF_SPACE_SHIFT) & 0xff;
    if (space === ReferenceSpace.Value) return false;
    if (space === ReferenceSpace.Type || space === ReferenceSpace.Typeof) return true;
    return (flags & (REF_FLAG_READ | REF_FLAG_WRITE)) === 0;
  }

  symbolUseStart(symbolId) {
    return this.useRanges[symbolId * USE_RANGE_WORDS];
  }

  symbolUseCount(symbolId) {
    return this.useRanges[symbolId * USE_RANGE_WORDS + 1];
  }

  symbolUseAt(symbolId, offset) {
    const start = this.useRanges[symbolId * USE_RANGE_WORDS];
    return ~this.useIds[start + offset];
  }
}
