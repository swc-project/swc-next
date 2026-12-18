// Internal SWC Next transport; these constants mirror crates/swc_ecma_semantic/src/ffi.rs,
// scope.rs, and binder.rs and do not follow semver.

export const FORMAT_VERSION = 1;
export const HEADER_WORDS = 10;
export const HEADER_SIZE = HEADER_WORDS * 4;

/** `root_scope_id` is not 0 and scope 0 has no bindings; treat root's parent as absent. */
export const HEADER_FLAG_HIDE_EMPTY_GLOBAL = 1 << 16;

export const NODE_SEMANTIC_TAG_SHIFT = 30;
export const NODE_SEMANTIC_PAYLOAD_MASK = 0x3fff_ffff;
export const NODE_SEMANTIC_TAG_NONE = 0;
export const NODE_SEMANTIC_TAG_SYMBOL = 1;
export const NODE_SEMANTIC_TAG_REFERENCE = 2;
export const NODE_SEMANTIC_TAG_SCOPE = 3;

/** Raw `ScopeKind` discriminants from `crates/swc_ecma_semantic/src/scope.rs`. */
export const ScopeKind = Object.freeze({
  Global: 0,
  Module: 1,
  Function: 2,
  Block: 3,
  With: 4,
  Class: 5,
  ClassDecorator: 6,
  StaticBlock: 7,
  TsModule: 8,
  TsTypeParameters: 9,
  TsSignatureReturn: 10,
  TsSignatureParameter: 11,
  TsConditionalExtends: 12,
  TsInferConstraint: 13,
  FunctionBody: 14,
});

/** Raw `ScopeFlags` bitmask from `crates/swc_ecma_semantic/src/scope.rs`. */
export const ScopeFlags = Object.freeze({
  STRICT: 1 << 0,
  ARGUMENTS_BARRIER: 1 << 1,
  HAS_TS_CONTAINERS: 1 << 2,
  IN_TS_LOOKUP_VIEW: 1 << 3,
});

/** Raw `SymbolFlags` bitmask from `crates/swc_ecma_semantic/src/binder.rs`. */
export const SymbolFlags = Object.freeze({
  FUNCTION_SCOPED_VAR: 1 << 0,
  BLOCK_SCOPED_VAR: 1 << 1,
  FUNCTION: 1 << 2,
  CLASS: 1 << 3,
  REGULAR_ENUM: 1 << 4,
  CONST_ENUM: 1 << 5,
  VALUE_MODULE: 1 << 6,
  INTERFACE: 1 << 7,
  TYPE_ALIAS: 1 << 8,
  TYPE_PARAMETER: 1 << 9,
  NAMESPACE_MODULE: 1 << 10,
  IMPORT: 1 << 11,
  TYPE_IMPORT: 1 << 12,
  CONST_VAR: 1 << 13,
  AMBIENT: 1 << 14,
  PARAMETER: 1 << 15,
  CATCH_VAR: 1 << 16,
  EXPORTED: 1 << 17,
  IS_DEFAULT: 1 << 18,
  ENUM_MEMBER: 1 << 19,
  NON_ANNEX_B_FUNCTION: 1 << 20,
  CONST_ENUM_ONLY_MODULE: 1 << 21,
  UMD_EXPORT: 1 << 22,
  IMPORT_EQUALS: 1 << 23,
  FUNCTION_EXPRESSION: 1 << 24,
  CLASS_EXPRESSION: 1 << 25,
  ANNEX_B_IF_FUNCTION: 1 << 26,
  FUNCTION_IMPLEMENTATION: 1 << 27,

  ANY_IMPORT: (1 << 11) | (1 << 12),
  VALUE_SPACE:
    (1 << 0) |
    (1 << 1) |
    (1 << 2) |
    (1 << 3) |
    (1 << 4) |
    (1 << 5) |
    (1 << 6) |
    (1 << 19),
  TYPE_SPACE:
    (1 << 3) |
    (1 << 4) |
    (1 << 5) |
    (1 << 7) |
    (1 << 8) |
    (1 << 9) |
    (1 << 19),
  NAMESPACE_SPACE: (1 << 6) | (1 << 10) | (1 << 4) | (1 << 5),
});

export const REF_FLAG_READ = 1 << 0;
export const REF_FLAG_WRITE = 1 << 1;
export const REF_SPACE_SHIFT = 8;

/** Raw `ReferenceSpace` discriminants from `crates/swc_ecma_semantic/src/binder.rs`. */
export const ReferenceSpace = Object.freeze({
  Value: 0,
  Type: 1,
  Namespace: 2,
  Typeof: 3,
  Any: 4,
});

export const TS_SPACE_VALUE = 1 << 0;
export const TS_SPACE_TYPE = 1 << 1;
export const TS_SPACE_NAMESPACE = 1 << 2;
export const TS_SPACE_TYPEOF = 1 << 3;

export const BindingKind = Object.freeze({
  Var: 0,
  Let: 1,
  Const: 2,
  Param: 3,
  Catch: 4,
  Function: 5,
  Class: 6,
  Import: 7,
  Type: 8,
  Enum: 9,
  Namespace: 10,
});
