export interface FormatRangeOptions {
  /** YAML uses spaces for indentation. Defaults to 2. */
  indentWidth?: number;
  proseWrap?: "preserve" | "always" | "never";
  singleQuote?: boolean;
  bracketSpacing?: boolean;
  trailingCommas?: "all" | "es5" | "none";
}

/** Expand a half-open UTF-16 selection to complete YAML entries. */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
