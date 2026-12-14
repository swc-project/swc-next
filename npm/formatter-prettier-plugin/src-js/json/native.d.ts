/** Syntax options for native JSON range formatting. */
export interface FormatRangeOptions {
  /** Defaults to JSON. Only JSONC can print trailing commas. */
  lang?: "json" | "jsonc";
  bracketSpacing?: boolean;
  objectWrap?: "preserve" | "collapse";
  trailingCommas?: "all" | "es5" | "none";
}

/**
 * Select the smallest complete value covering a half-open UTF-16 range.
 * A selection within a property key returns the unchanged key alone.
 * A selection inside a `prettier-ignore` region returns null.
 */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
