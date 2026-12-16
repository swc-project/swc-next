import type { WalkHooks } from "@swc-next/walker";
import type { Node } from "@swc-next/types";
import type {
  TransformApiOptions as BindingTransformApiOptions,
  TransformerConfig,
  JsOutput,
  SourceMap,
} from "./binding.js";

export type {
  AmdModuleConfig,
  Assumptions,
  CommentMode,
  CommonJsModuleConfig,
  DecoratorConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  JsOutput,
  JsxConfig,
  Lang,
  ParserConfig,
  PolyfillConfig,
  PreserveModuleConfig,
  ReactRefreshConfig,
  SourceMap,
  SourceType,
  SystemJsModuleConfig,
  TransformerConfig,
  TypeScriptConfig,
  UmdModuleConfig,
} from "./binding.js";

export type ModuleConfig = NonNullable<TransformerConfig["module"]>;

/** `JsOutput` of a call without `inputSourceMap`, whose map has the content of
 * every source. */
export type DirectJsOutput = Omit<JsOutput, "map"> & {
  map?: Omit<SourceMap, "sourcesContent"> & { sourcesContent: string[] };
};

/** Transform JavaScript or TypeScript source synchronously.
 * Without active plugins, syntax and transform diagnostics are returned in `diagnostics`.
 * With active plugins, invalid input, enabled semantic errors, or errors from built-in
 * transforms throw SyntaxError before later hooks.
 * Source maps and preserved comments use positions in the original source.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: (TransformApiOptions & { inputSourceMap?: undefined }) | undefined | null,
): DirectJsOutput;
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;

/** Synchronous AST plugin. Same-stage visitors share one walk with callbacks in array order. */
export interface JsPlugin {
  name: string;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: "afterParse" | "beforeCodegen";
  visitor: WalkHooks<unknown, Node>;
}

export interface TransformApiOptions extends BindingTransformApiOptions {
  plugins?: readonly JsPlugin[];
}
