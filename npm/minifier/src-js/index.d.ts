import type { Diagnostic, MinifyApiOptions, JsOutput } from "./binding.js";

export type {
  CommentMode,
  CompressConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  JsOutput,
  Lang,
  MangleConfig,
  ManglePropsConfig,
  MinifierConfig,
  MinifyApiOptions,
  MinifyTarget,
  ParserConfig,
  SourceMap,
  SourceType,
} from "./binding.js";

export interface DiagnosticError extends SyntaxError {
  readonly diagnostics: Diagnostic[];
}

/** Minify JavaScript source synchronously without lowering TypeScript or JSX
 * syntax. Compact printing is controlled by `generator.minify` and defaults to
 * true. Error diagnostics (including syntax errors, invalid `minifier.define`
 * entries, and an invalid `minifier.mangle.props.regex`) throw a
 * `DiagnosticError` (`SyntaxError` with `diagnostics` attached).
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this minifySync again while it is encoding options.
 */
export declare function minifySync(
  source: string,
  options?: MinifyApiOptions | undefined | null,
): JsOutput;
