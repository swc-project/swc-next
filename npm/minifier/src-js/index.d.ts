import type { MinifyApiOptions, JsOutput } from "./binding.js";

export type {
  CommentMode,
  CompressConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  JsOutput,
  MangleConfig,
  ManglePropsConfig,
  MinifierConfig,
  MinifyApiOptions,
  MinifyTarget,
  SourceMap,
} from "./binding.js";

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
