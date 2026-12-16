import type { Diagnostic, TransformApiOptions } from "@swc-next/core";

export type SwcNextLoaderOptions = Omit<TransformApiOptions, "inputSourceMap"> & {
  /**
   * Source Map v3 JSON of the input. Defaults to the previous loader's source map when
   * source maps are enabled. `null` keeps the map to the loader's direct input.
   */
  inputSourceMap?: string | null;
};

export interface RawSourceMap {
  version: number;
  sources: string[];
  names: string[];
  mappings: string;
  file?: string;
  sourceRoot?: string;
  sourcesContent?: Array<string | null>;
  ignoreList?: number[];
}

/** Index source map, whose sections contain source maps. */
export interface RawIndexSourceMap {
  version: number;
  file?: string;
  sections: Array<{
    offset: { line: number; column: number };
    map: RawSourceMap | RawIndexSourceMap;
  }>;
}

export class SwcNextLoaderError extends Error {
  readonly diagnostics: Diagnostic[];
  constructor(message: string, diagnostics?: Diagnostic[]);
}

export interface LoaderContext<Options = SwcNextLoaderOptions> {
  readonly resourcePath: string;
  readonly sourceMap: boolean;
  cacheable?: (flag?: boolean) => void;
  getOptions?: () => Options;
  emitWarning?: (warning: Error) => void;
  callback: (
    err: Error | null | undefined,
    content?: string | Buffer,
    sourceMap?: string | RawSourceMap,
  ) => void;
}

export interface LoaderResult {
  code: string;
  map?: RawSourceMap;
  inputSourceMap?: string | RawSourceMap | RawIndexSourceMap | null;
}

export interface LoaderCustomizer<Options = SwcNextLoaderOptions> {
  options?: (
    options: Options,
    context: LoaderContext<Options>,
  ) => SwcNextLoaderOptions | void;
  result?: (
    result: LoaderResult,
    context: LoaderContext<Options>,
  ) => { code: string; map?: string | RawSourceMap };
}

export type SwcNextLoader<Options = SwcNextLoaderOptions> = (
  this: LoaderContext<Options>,
  source: string | Buffer,
  inputSourceMap?: string | RawSourceMap | RawIndexSourceMap | null,
) => void;

export declare function createLoader<Options = SwcNextLoaderOptions>(
  customize?: LoaderCustomizer<Options>,
): SwcNextLoader<Options>;

declare const swcNextLoader: SwcNextLoader<SwcNextLoaderOptions>;

export default swcNextLoader;
