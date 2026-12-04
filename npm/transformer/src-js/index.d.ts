import type {
  TransformApiOptions,
  TransformerConfig,
  JsOutput,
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
  TransformApiOptions,
  TransformerConfig,
  TypeScriptConfig,
  UmdModuleConfig,
} from "./binding.js";

export type ModuleConfig = NonNullable<TransformerConfig["module"]>;

/** Transform JavaScript or TypeScript source synchronously.
 * Syntax and transform diagnostics are returned in `diagnostics`.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;
