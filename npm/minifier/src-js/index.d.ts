import type { MinifyApiOptions, JsOutput, SourceMap } from "./binding.js";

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

/** `JsOutput` of a call without `inputSourceMap`, whose map has the content of
 * every source. */
export type DirectJsOutput = Omit<JsOutput, "map"> & {
  map?: Omit<SourceMap, "sourcesContent"> & { sourcesContent: string[] };
};

/** Minify JavaScript source synchronously without lowering TypeScript or JSX
 * syntax. Compact printing is controlled by `generator.minify` and defaults to
 * false. Syntax diagnostics and an invalid `minifier.mangle.props.regex` are
 * returned in `diagnostics`.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this minifySync again while it is encoding options.
 */
export declare function minifySync(
  source: string,
  options?: (MinifyApiOptions & { inputSourceMap?: undefined }) | undefined | null,
): DirectJsOutput;
export declare function minifySync(
  source: string,
  options?: MinifyApiOptions | undefined | null,
): JsOutput;
