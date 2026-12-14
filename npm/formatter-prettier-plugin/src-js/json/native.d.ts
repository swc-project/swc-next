/** Syntax options for native JSON range formatting. */
export interface FormatRangeOptions {
  /** Defaults to the language inferred from filepath, or JSON. Only JSONC can print trailing commas. */
  lang?: "json" | "jsonc" | "json-stringify";
  filepath?: string;
  /** Sort package.json fields, scripts, dependencies and export conditions. Defaults to false. */
  sortPackageJson?: boolean;
  bracketSpacing?: boolean;
  objectWrap?: "preserve" | "collapse";
  trailingCommas?: "all" | "es5" | "none";
}

/**
 * Stringify and package manifests expand a nonempty range to the whole file.
 * JSON and JSONC select the smallest complete value covering the UTF-16 range.
 * A selection within a property key returns the unchanged key alone.
 * A selection inside a `prettier-ignore` region returns null.
 */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
