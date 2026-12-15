import { decodeFormatDocOutput } from "@swc-next/protocol/formatter";

export function documentBuffer(bytes, source) {
  const result = decodeFormatDocOutput(bytes, source);
  if (result.error) {
    const error = new SyntaxError(result.error.message);
    error.start = result.error.start;
    error.end = result.error.end;
    throw error;
  }
  return result.buffer;
}

// Native callers use UTF-16 offsets. The Prettier host also needs line and column.
export function withLocation(error, source, lineBreak) {
  if (
    error instanceof SyntaxError &&
    Number.isInteger(error.start) &&
    Number.isInteger(error.end)
  ) {
    const location = (offset) => {
      const lines = source.slice(0, offset).split(lineBreak);
      return { line: lines.length, column: lines.at(-1).length + 1 };
    };
    error.loc = { start: location(error.start), end: location(error.end) };
    const { line, column } = error.loc.start;
    error.message += " (" + line + ":" + column + ")";
  }
  return error;
}
