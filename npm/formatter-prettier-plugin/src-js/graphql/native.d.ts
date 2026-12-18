export interface FormatRangeOptions {
  /** Add spaces inside nonempty object values. Defaults to true. */
  bracketSpacing?: boolean;
}

/** Expand a UTF-16 selection to complete GraphQL definitions. */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
