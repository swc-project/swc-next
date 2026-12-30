import type { Program } from "@swc-next/types";
import type { ModuleRecord } from "@swc-next/types/module";
import type { Semantic } from "@swc-next/types/semantic";
export type * from "@swc-next/types";
export type * from "@swc-next/types/module";
export type * from "@swc-next/types/semantic";

import type { Diagnostic, ParserConfig } from "./binding.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export type { CommentMode, Diagnostic, DiagnosticLabel, ParserConfig } from "./binding.js";

export interface DiagnosticError extends SyntaxError {
  readonly diagnostics: Diagnostic[];
}

export interface ParseApiOptions extends ParserConfig {
  /** Return diagnostics and the recovered AST instead of throwing a `DiagnosticError`. @default false */
  errorRecovery?: boolean;
  /** Analyze scopes, bindings, and references and attach a read-only `semantic` snapshot to the result. @default false */
  semantic?: boolean;
}

export interface Comment {
  type: "Line" | "Block";
  value: string;
  start: number;
  end: number;
}

export interface ParseResult {
  readonly program: Program;
  readonly comments: Comment[];
  /** Parser diagnostics and, when semanticErrors is enabled, semantic early errors. Decoded lazily. */
  readonly diagnostics: Diagnostic[];
  /** Syntactic ECMAScript module metadata for the parsed file. Computed lazily. */
  readonly module: ModuleRecord;
}

export interface SemanticParseResult extends ParseResult {
  /** Read-only semantic snapshot for the parsed AST. */
  readonly semantic: Semantic;
}

export declare function parseSync(
  source: string,
  options: ParseApiOptions & { semantic: true },
): SemanticParseResult;
export declare function parseSync(
  source: string,
  options?: (ParseApiOptions & { semantic?: false | undefined }) | undefined | null,
): ParseResult;
export declare function parseSync(
  source: string,
  options?: ParseApiOptions | undefined | null,
): ParseResult & { readonly semantic?: Semantic };
