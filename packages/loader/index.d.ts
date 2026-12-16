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

/** Source map that a previous loader passes. */
export interface RawInputSourceMap {
  version: number;
  sources: Array<string | null>;
  names?: string[] | null;
  mappings: string;
  file?: string | null;
  sourceRoot?: string | null;
  sourcesContent?: Array<string | null> | null;
  ignoreList?: number[] | null;
  /** Deprecated form of `ignoreList`, used when `ignoreList` is absent. */
  x_google_ignoreList?: number[] | null;
}

/** Index source map, whose sections contain source maps. */
export interface RawIndexSourceMap {
  version: number;
  file?: string | null;
  sections: Array<{
    offset: { line: number; column: number };
    map: RawInputSourceMap | RawIndexSourceMap;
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
  inputSourceMap?: string | RawInputSourceMap | RawIndexSourceMap | null;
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
  inputSourceMap?: string | RawInputSourceMap | RawIndexSourceMap | null,
) => void;

export declare function createLoader<Options = SwcNextLoaderOptions>(
  customize?: LoaderCustomizer<Options>,
): SwcNextLoader<Options>;

declare const swcNextLoader: SwcNextLoader<SwcNextLoaderOptions>;

export default swcNextLoader;
