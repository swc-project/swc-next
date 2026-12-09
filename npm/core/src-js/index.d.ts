import type { Program } from "@swc-next/types";
export type * from "@swc-next/types";
export * from "@swc-next/walker";

import type {
  Diagnostic,
  GeneratorConfig,
  GenerateOutput,
  MinifyApiOptions,
  ParserConfig,
  TransformApiOptions,
  TransformerConfig,
  JsOutput,
} from "./binding.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export type {
  AmdModuleConfig,
  Assumptions,
  CommentMode,
  CommonJsModuleConfig,
  CompressConfig,
  DecoratorConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  GenerateOutput,
  JsOutput,
  JsxConfig,
  MangleConfig,
  ManglePropsConfig,
  MinifierConfig,
  MinifyApiOptions,
  ParserConfig,
  PolyfillConfig,
  PreserveModuleConfig,
  ReactRefreshConfig,
  SourceMap,
  SystemJsModuleConfig,
  TransformApiOptions,
  TransformerConfig,
  TypeScriptConfig,
  UmdModuleConfig,
} from "./binding.js";

export type ModuleConfig = NonNullable<TransformerConfig["module"]>;

export type GenerateApiOptions = GeneratorConfig;

export interface ParseApiOptions extends ParserConfig {
  /** Return diagnostics and the recovered AST instead of throwing the first diagnostic. @default false */
  errorRecovery?: boolean;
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
}

export declare function parseSync(
  source: string,
  options?: ParseApiOptions | undefined | null,
): ParseResult;

export declare function generateSync(
  program: Program,
  options?: GenerateApiOptions | undefined | null,
): GenerateOutput;

/** Transform JavaScript or TypeScript source synchronously.
 * Syntax and transform diagnostics are returned in `diagnostics`.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;

/** Minify JavaScript source synchronously without lowering TypeScript or JSX
 * syntax. Compact printing is controlled by `generator.minify` and defaults to
 * false. Syntax diagnostics and an invalid `minifier.mangle.props.regex` are
 * returned in `diagnostics`.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this minifySync again while it is encoding options.
 */
export declare function minifySync(
  source: string,
  options?: MinifyApiOptions | undefined | null,
): JsOutput;
