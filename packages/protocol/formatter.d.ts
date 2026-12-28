/** Internal, version-matched SWC formatter transport. */
export declare function encodePrintConfig(options?: object | null): Uint8Array;
export declare function encodeFormatterConfig(
  options?: object | null,
): Uint8Array;
export declare function validateSourceRange(
  source: string,
  range: { start: number; end: number },
): { start: number; end: number };
export declare function decodeRangeRecord(
  records: Uint8Array[],
  sourceLength: number,
  sourceWhitespace?: "ascii",
): { start: number; end: number; sourceWhitespace?: "ascii" } | null;
export declare function rangeLineContext(
  source: string,
  start: number,
  sourceWhitespace?: "ascii",
): { prefix: string; indent: string };
export declare function decodeFormatDocOutput(
  buffer: Uint8Array,
  source: string,
):
  | {
      buffer: Uint8Array;
      error?: never;
    }
  | {
      buffer?: never;
      error: { message: string; start: number; end: number };
    };
export declare function decodePrintDocOutput(buffer: Uint8Array): {
  formatted: string;
  cursorNodeStart?: number;
  cursorNodeText?: string;
};
