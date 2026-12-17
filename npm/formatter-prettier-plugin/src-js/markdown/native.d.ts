/** Markdown syntax, embedded formatting and layout for one native request. */
export interface FormatRangeOptions {
  /** Source dialect. Defaults to Markdown. */
  dialect?: "markdown" | "mdx";
  proseWrap?: "preserve" | "always" | "never";
  singleQuote?: boolean;
  lineWidth?: number;
  indentStyle?: "tab" | "space";
  indentWidth?: number;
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
