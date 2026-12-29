export type * from "#protocol/index";
export * from "./walker/index.js";
export { readAst, AstView, NodeView, NodeKind, AstList } from "#protocol/index";
import type { AstView, AstNode, Program } from "#protocol/index";

import type {
  Diagnostic,
  GeneratorConfig,
  GenerateOutput,
  ParserConfig,
  TransformApiOptions,
  SourceMap,
  JsOutput as BindingJsOutput,
} from "./binding.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export type {
  CommentMode,
  Diagnostic,
  DiagnosticLabel,
  ParserConfig,
  GeneratorConfig,
  GenerateOutput,
  TransformApiOptions,
  SourceMap,
} from "./binding.js";

export interface JsOutput extends BindingJsOutput {
  /** Non-error diagnostics in emission order. Absent when there are none. */
  diagnostics?: Diagnostic[];
}

export interface DiagnosticError extends SyntaxError {
  readonly diagnostics: Diagnostic[];
}

export type GenerateApiOptions = GeneratorConfig;

export interface ParseApiOptions extends ParserConfig {
  /** Return diagnostics and the recovered AST instead of throwing a `DiagnosticError`. @default false */
  errorRecovery?: boolean;
}

export type ParseResult = AstView;

export declare function parseSync(
  source: string,
  options?: ParseApiOptions | undefined | null,
): AstView;

/** Serialize source, native AST and diagnostics into one self-contained AST buffer. */
export declare function parseBufferSync(
  source: string,
  options?: Omit<ParseApiOptions, "errorRecovery"> | undefined | null,
): Uint8Array;

export declare function generateSync(
  program: AstNode<Program>,
  options?: GenerateApiOptions | undefined | null,
): GenerateOutput;

/** Parse, transform, and print source synchronously.
 * Error diagnostics throw a `DiagnosticError` (`SyntaxError` with `diagnostics` attached).
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;

/**
 * Generate a validated AST base/extension pair produced by AstView.encode().
 * Pass immutable buffers; copy shared backing stores such as SharedArrayBuffer
 * into a non-shared Uint8Array first.
 */
export declare function generateBuffersSync(
  buffer: Uint8Array,
  extension?: Uint8Array | null,
  options?: GenerateApiOptions | undefined | null,
): GenerateOutput;
