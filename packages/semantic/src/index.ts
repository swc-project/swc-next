export {
  BindingKind,
  ReferenceSpace,
  ScopeFlags,
  ScopeKind,
  SemanticBuffer,
  SymbolFlags,
  decodeSemantic,
  type BindingKindValue,
  type ReferenceSpaceValue,
  type ScopeKindValue,
} from "@swc-next/protocol/semantic";
export { Binding } from "./binding.js";
export { Declaration } from "./declaration.js";
export { Reference } from "./reference.js";
export { Scope } from "./scope.js";
export { Semantic, createSemantic } from "./semantic.js";
export type {
  BindingKindName,
  LookupSpace,
  ReferenceSpaceName,
  ScopeKindName,
  SemanticNodeResolver,
  SemanticOptions,
} from "./types.js";
