// Internal SWC Next transport; this API and format do not follow semver.
export const FORMAT_VERSION: 1;
export const HEADER_WORDS: 10;
export const HEADER_SIZE: 40;
export const HEADER_FLAG_HIDE_EMPTY_GLOBAL: number;

export const NODE_SEMANTIC_TAG_SHIFT: 30;
export const NODE_SEMANTIC_PAYLOAD_MASK: number;
export const NODE_SEMANTIC_TAG_NONE: 0;
export const NODE_SEMANTIC_TAG_SYMBOL: 1;
export const NODE_SEMANTIC_TAG_REFERENCE: 2;
export const NODE_SEMANTIC_TAG_SCOPE: 3;

export const ScopeKind: Readonly<{
  Global: 0;
  Module: 1;
  Function: 2;
  Block: 3;
  With: 4;
  Class: 5;
  ClassDecorator: 6;
  StaticBlock: 7;
  TsModule: 8;
  TsTypeParameters: 9;
  TsSignatureReturn: 10;
  TsSignatureParameter: 11;
  TsConditionalExtends: 12;
  TsInferConstraint: 13;
  FunctionBody: 14;
}>;
export type ScopeKindValue = (typeof ScopeKind)[keyof typeof ScopeKind];

export const ScopeFlags: Readonly<{
  STRICT: number;
  ARGUMENTS_BARRIER: number;
  HAS_TS_CONTAINERS: number;
  IN_TS_LOOKUP_VIEW: number;
}>;

export const SymbolFlags: Readonly<{
  FUNCTION_SCOPED_VAR: number;
  BLOCK_SCOPED_VAR: number;
  FUNCTION: number;
  CLASS: number;
  REGULAR_ENUM: number;
  CONST_ENUM: number;
  VALUE_MODULE: number;
  INTERFACE: number;
  TYPE_ALIAS: number;
  TYPE_PARAMETER: number;
  NAMESPACE_MODULE: number;
  IMPORT: number;
  TYPE_IMPORT: number;
  CONST_VAR: number;
  AMBIENT: number;
  PARAMETER: number;
  CATCH_VAR: number;
  EXPORTED: number;
  IS_DEFAULT: number;
  ENUM_MEMBER: number;
  NON_ANNEX_B_FUNCTION: number;
  CONST_ENUM_ONLY_MODULE: number;
  UMD_EXPORT: number;
  IMPORT_EQUALS: number;
  FUNCTION_EXPRESSION: number;
  CLASS_EXPRESSION: number;
  ANNEX_B_IF_FUNCTION: number;
  FUNCTION_IMPLEMENTATION: number;
  ANY_IMPORT: number;
  VALUE_SPACE: number;
  TYPE_SPACE: number;
  NAMESPACE_SPACE: number;
}>;

export const REF_FLAG_READ: number;
export const REF_FLAG_WRITE: number;
export const REF_SPACE_SHIFT: 8;

export const ReferenceSpace: Readonly<{
  Value: 0;
  Type: 1;
  Namespace: 2;
  Typeof: 3;
  Any: 4;
}>;
export type ReferenceSpaceValue = (typeof ReferenceSpace)[keyof typeof ReferenceSpace];

export const TS_SPACE_VALUE: number;
export const TS_SPACE_TYPE: number;
export const TS_SPACE_NAMESPACE: number;
export const TS_SPACE_TYPEOF: number;

export const BindingKind: Readonly<{
  Var: 0;
  Let: 1;
  Const: 2;
  Param: 3;
  Catch: 4;
  Function: 5;
  Class: 6;
  Import: 7;
  Type: 8;
  Enum: 9;
  Namespace: 10;
}>;
export type BindingKindValue = (typeof BindingKind)[keyof typeof BindingKind];

export function deriveBindingKind(flags: number): BindingKindValue;
export function flagsVisibleIn(flags: number, space: ReferenceSpaceValue): boolean;
export function decodeSemantic(buffer: ArrayBuffer | ArrayBufferView): SemanticBuffer;

export class SemanticBuffer {
  readonly version: number;
  readonly hideEmptyGlobal: boolean;
  readonly rootScopeId: number;
  readonly nodeCount: number;
  readonly scopeCount: number;
  readonly symbolCount: number;
  readonly declarationCount: number;
  readonly referenceCount: number;
  readonly useCount: number;
  readonly tsImportAliasCount: number;

  readonly nodeSemantic: Uint32Array;
  readonly scopes: Uint32Array;
  readonly symbolFlags: Uint32Array;
  readonly symbolDeclarations: Uint32Array;
  readonly declarations: Uint32Array;
  readonly references: Uint32Array;
  readonly useIds: Uint32Array;
  readonly useRanges: Uint32Array;
  readonly redeclared: Uint32Array;
  readonly tsImportAliasSpaces: Uint32Array;

  nodeSemanticRaw(nodeId: number): number;
  symbolOfNode(nodeId: number): number;
  referenceOfNode(nodeId: number): number;
  scopeOfNode(nodeId: number): number;

  scopeNode(scopeId: number): number;
  scopeParent(scopeId: number): number;
  scopeKind(scopeId: number): ScopeKindValue;
  scopeFlags(scopeId: number): number;
  isArgumentsBarrier(scopeId: number): boolean;
  isStrictScope(scopeId: number): boolean;
  scopeSymbols(scopeId: number): Int32Array;

  symbolFlagsOf(symbolId: number): number;
  symbolPrimaryDeclaration(symbolId: number): number;
  declNode(declId: number): number;
  declSymbol(declId: number): number;
  declScope(declId: number): number;
  declFlags(declId: number): number;
  declKind(declId: number): BindingKindValue;
  isDeclAmbient(declId: number): boolean;
  declVisibleIn(declId: number, space: ReferenceSpaceValue): boolean;
  declSpaceMask(declId: number): number;
  declarationOfNode(nodeId: number): number;
  symbolDeclNode(symbolId: number): number;
  symbolScope(symbolId: number): number;
  bindingKind(symbolId: number): BindingKindValue;
  isRedeclared(symbolId: number): boolean;
  symbolAllDeclarations(symbolId: number): readonly number[];
  tsImportAliasSpaceMask(symbolId: number): number;
  symbolVisibleIn(symbolId: number, space: ReferenceSpaceValue): boolean;
  isConstantBinding(symbolId: number): boolean;

  refNode(refId: number): number;
  refSymbol(refId: number): number;
  refScope(refId: number): number;
  refFlags(refId: number): number;
  isRefRead(refId: number): boolean;
  isRefWrite(refId: number): boolean;
  refSpace(refId: number): ReferenceSpaceValue;
  isTypeRef(refId: number): boolean;
  symbolUseStart(symbolId: number): number;
  symbolUseCount(symbolId: number): number;
  symbolUseAt(symbolId: number, offset: number): number;
}
