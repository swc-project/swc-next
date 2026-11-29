import type { WalkHooks } from "@swc-next/walker";
import type { Node } from "@swc-next/types";
import type { TransformApiOptions as BindingTransformApiOptions, JsOutput } from "./binding.js";

export type {
  Assumptions,
  CommentMode,
  DecoratorConfig,
  Diagnostic,
  DiagnosticLabel,
  GeneratorConfig,
  JsOutput,
  JsxConfig,
  Lang,
  ModuleConfig,
  ParserConfig,
  ReactRefreshConfig,
  SourceType,
  TransformerConfig,
  TypeScriptConfig,
} from "./binding.js";

/** Transform JavaScript or TypeScript source synchronously.
 * Without JavaScript plugins, syntax and transform diagnostics are returned in `diagnostics`.
 * With JavaScript plugins, invalid input, enabled semantic errors, or errors from built-in
 * transforms throw SyntaxError before later hooks.
 * Nonempty JavaScript plugins do not support source maps or preserved source comments.
 * Options encoding is not reentrant. Option getters and Proxy traps must not
 * call this transformSync again while it is encoding options.
 */
export declare function transformSync(
  source: string,
  options?: TransformApiOptions | undefined | null,
): JsOutput;

/** Pipeline stage for transform plugins. */
export type PluginStage = "afterParse" | "beforeCodegen";

/** Synchronous AST plugin. Same-stage visitors share one walk with callbacks in array order. */
export interface JsPlugin {
  name: string;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: PluginStage;
  visitor: WalkHooks<unknown, Node>;
}

/** Configuration object for a native or Wasm transform plugin pass. */
export interface BinaryPluginDescriptor {
  path: string;
  /** Opaque UTF-8 string or JSON-serializable object passed to the plugin. */
  config?: string | Record<string, unknown>;
  /** Run before built-in transforms (default) or after them, just before printing. */
  stage?: PluginStage;
}

/** Entry for `nativePlugins`: absolute path, `[path, config?]`, or `{ path, config?, stage? }`. */
export type NativePluginEntry =
  | string
  | readonly [path: string, config?: string | Record<string, unknown>]
  | BinaryPluginDescriptor;

/** Entry for `wasmPlugins`: absolute path, `[path, config?]`, or `{ path, config?, stage? }`. */
export type WasmPluginEntry =
  | string
  | readonly [path: string, config?: string | Record<string, unknown>]
  | BinaryPluginDescriptor;

export interface TransformApiOptions extends BindingTransformApiOptions {
  plugins?: readonly JsPlugin[];
  /** Ordered native shared-library transform plugins implementing the v2 full-AST C ABI.
   * Requires the native Node.js binding and cannot be combined with `plugins` or `wasmPlugins`.
   */
  nativePlugins?: readonly NativePluginEntry[];
  /** Ordered sandboxed Wasm transform plugins implementing the v2 full-AST ABI.
   * Requires the native Node.js binding and cannot be combined with `plugins` or `nativePlugins`.
   */
  wasmPlugins?: readonly WasmPluginEntry[];
}
