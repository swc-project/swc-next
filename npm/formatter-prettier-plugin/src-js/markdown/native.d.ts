/** Syntax and embedded formatting options for a native Markdown selection. */
export interface FormatRangeOptions {
  /** Source dialect. Defaults to Markdown. */
  dialect?: "markdown" | "mdx";
  proseWrap?: "preserve" | "always" | "never";
  singleQuote?: boolean;
  /** Match the printer to preserve newlines in JSX attribute values. */
  lineEnding?: "lf" | "crlf" | "cr";
  /** Format supported fenced languages with the native host. Defaults to true. */
  includeEmbeds?: boolean;
}

/** Select complete Markdown blocks using a half-open range of UTF-16 code units. */
export declare function formatRange(
  source: string,
  requested: { start: number; end: number },
  options?: FormatRangeOptions | null,
): { start: number; end: number; docBuffer: Uint8Array } | null;
