import type { SourceMap } from "@swc-next/protocol/output";
import type { Diagnostic } from "@swc-next/protocol/ast/decode";
import type { Lang, Program, SourceType } from "@swc-next/types";
import type { BindingKind, ScopeKind } from "@swc-next/types/semantic";

export type TargetOption =
  | "esnext"
  | "es2022"
  | "es2021"
  | "es2020"
  | "es2019"
  | "es2018"
  | "es2017"
  | "es2016"
  | "es2015";

export type ModuleOption =
  | "preserve"
  | "commonjs"
  | "amd"
  | "umd"
  | "systemjs";

export type JsxRuntimeOption = "automatic" | "classic";
export type DecoratorVersionOption = "2023-11" | "legacy";

export interface AssumptionsOptions {
  constantSuper: boolean;
  ignoreFunctionLength: boolean;
  noDocumentAll: boolean;
  objectRestNoSymbols: boolean;
  privateFieldsAsProperties: boolean;
  pureGetters: boolean;
  setPublicClassFields: boolean;
  setSpreadProperties: boolean;
}

export interface Options {
  sourceMap: boolean;
  comments: "all" | "none";
  parser: {
    lang: Lang;
    sourceType: SourceType;
    preserveParens: boolean;
    semanticErrors: boolean;
  };
  transformer: {
    target: TargetOption;
    module: ModuleOption;
    typescript: {
      enabled: boolean;
      verbatimModuleSyntax: boolean;
    };
    jsx: {
      enabled: boolean;
      runtime: JsxRuntimeOption;
      development: boolean;
      sourceSelf: boolean;
    };
    decorators: {
      enabled: boolean;
      version: DecoratorVersionOption;
      metadata: boolean;
    };
    assumptions: AssumptionsOptions;
  };
  generator: {
    minify: boolean;
    asciiOnly: boolean;
    inlineScript: boolean;
  };
}

export interface PlaygroundState {
  source: string;
  options: Options;
}
export interface CompileRequest extends PlaygroundState {
  id: number;
}
export interface SemanticScope {
  id: number;
  kind: ScopeKind;
  parentId: number | null;
  childrenIds: number[];
  bindingIds: number[];
  nodeType?: string;
  range?: SourceRange;
  strict: boolean;
  argumentsBarrier: boolean;
}

export interface SemanticDeclaration {
  range: SourceRange;
  scopeId: number;
}

export interface SemanticBinding {
  id: number;
  name: string;
  kind: BindingKind;
  scopeId: number;
  range?: SourceRange;
  declarations: SemanticDeclaration[];
  referenceIds: number[];
  isReferenced: boolean;
  isConstant: boolean;
  isValue: boolean;
  isType: boolean;
  isExported: boolean;
  isAmbient: boolean;
  isRedeclared: boolean;
}

export interface SemanticReference {
  id: number;
  name: string;
  scopeId: number;
  bindingId: number | null;
  range?: SourceRange;
  isRead: boolean;
  isWrite: boolean;
  isType: boolean;
}

export interface SemanticSnapshot {
  rootScopeId: number;
  scopes: SemanticScope[];
  bindings: SemanticBinding[];
  references: SemanticReference[];
}

export type HighlightKind =
  | "declaration"
  | "read"
  | "write"
  | "type"
  | "unresolved"
  | "scope";

export interface EditorHighlight {
  range: SourceRange;
  kind: HighlightKind;
  label?: string;
}

export type CompileResponse =
  | {
      id: number;
      code: string;
      map?: SourceMap;
      ast: Program;
      semantic: SemanticSnapshot;
      diagnostics: Diagnostic[];
      duration: number;
    }
  | { id: number; error: string };
export type CompileResult = Extract<CompileResponse, { code: string }>;
export type SourceRange = { start: number; end: number };
