/** Layout options for a version-matched SWCD document. */
export interface PrintDocOptions {
  /** @default 80 */
  lineWidth?: number;
  /** @default 2 */
  indentWidth?: number;
  /** @default "space" */
  indentStyle?: "tab" | "space";
  /** @default "lf" */
  lineEnding?: "lf" | "crlf" | "cr";
}

/** Print an SWCD document with the Rust formatter. */
export declare function printDocBufferSync(
  buffer: Uint8Array,
  options?: PrintDocOptions | null,
): string;

export interface PrintDocResult {
  formatted: string;
  cursorNodeStart?: number;
  cursorNodeText?: string;
}

/** Prints an SWCD document and reports its emitted cursor range in UTF-16. */
export declare function printDocBufferWithCursorSync(
  buffer: Uint8Array,
  options?: PrintDocOptions | null,
): PrintDocResult;

/** Actual replacement bounds in the original JavaScript string, in UTF-16 code units. */
export interface SourceRange {
  start: number;
  /** Exclusive end. */
  end: number;
}

export interface RangeDocument extends SourceRange {
  /** Use CR/LF lines and space/tab indentation. Defaults to ECMAScript whitespace. */
  sourceWhitespace?: "ascii";
  /** A version-matched native SWCD replacement. Printing ignores cursor markers. */
  docBuffer: Uint8Array;
}

export interface FormatEdit extends SourceRange {
  replacement: string;
}

/**
 * Print the replacement in its original source. Width and indentation belong
 * here. Match the producer's lineEnding for JSX attributes.
 * A null or unchanged document yields null.
 */
export declare function printRange(
  source: string,
  document: RangeDocument | null,
  options?: PrintDocOptions | null,
): FormatEdit | null;
