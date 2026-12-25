/** Native JS/TS parser, syntax and layout options for one formatting request. */
export interface FormatRangeOptions {
  lang?: "js" | "jsx" | "ts" | "tsx" | "dts" | "mts" | "cts";
  sourceType?: "script" | "module" | "commonjs" | "unambiguous";
  semanticErrors?: boolean;
  lineWidth?: number;
  indentStyle?: "tab" | "space";
  indentWidth?: number;
  lineEnding?: "lf" | "crlf" | "cr";
  semicolons?: "always" | "as-needed";
  quoteStyle?: "double" | "single";
  jsxQuoteStyle?: "double" | "single";
  quoteProperties?: "as-needed" | "consistent" | "preserve";
  trailingCommas?: "all" | "es5" | "none";
  arrowParentheses?: "always" | "as-needed";
  bracketSpacing?: boolean;
  bracketSameLine?: boolean;
  singleAttributePerLine?: boolean;
  objectWrap?: "preserve" | "collapse";
  experimentalOperatorPosition?: "end" | "start";
  experimentalTernaries?: boolean;
}

/**
 * Select complete statements intersecting one half-open UTF-16 range.
 * Returns the actual bounds and a native SWCD buffer, or null for an empty
 * or uneditable selection. A selection touching half a surrogate pair includes
 * the entire scalar. SyntaxError offsets refer to the original source.
 */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
