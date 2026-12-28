export interface FormatRangeOptions {
  /** Defaults to the dialect inferred from filepath, then CSS. */
  dialect?: "css" | "postcss" | "scss" | "less";
  filepath?: string;
  singleQuote?: boolean;
  trailingCommas?: "all" | "es5" | "none";
  includeEmbeds?: boolean;
}

/** Expand a UTF-16 selection to complete stylesheet items. */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): {
  start: number;
  end: number;
  sourceWhitespace: "ascii";
  docBuffer: Uint8Array;
} | null;
