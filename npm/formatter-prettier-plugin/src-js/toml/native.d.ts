export interface FormatRangeOptions {
  /** Prefer literal strings when no escaping is required. */
  singleQuote?: boolean;
  /** Add spaces inside nonempty flat inline tables. */
  bracketSpacing?: boolean;
}

/** Expand a half-open UTF-16 selection to complete top-level TOML entries. */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
