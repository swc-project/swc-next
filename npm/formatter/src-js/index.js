import {
  printDocBufferSync as printBuffer,
  printDocBufferWithCursorSync as printBufferWithCursor,
  printRangeDocBufferSync as printRangeBuffer,
  wasmBinding,
} from "./binding.js";
import {
  encodePrintConfig,
  decodePrintDocOutput,
  rangeLineContext,
  validateSourceRange,
} from "@swc-next/protocol/formatter";

export function printDocBufferSync(buffer, options) {
  const config = encodePrintConfig(options);
  return printBuffer(inputBuffer(buffer), config);
}

export function printDocBufferWithCursorSync(buffer, options) {
  const config = encodePrintConfig(options);
  return decodePrintDocOutput(
    printBufferWithCursor(inputBuffer(buffer), config),
  );
}

export function printRange(source, rangeDocument, options) {
  if (rangeDocument === null) {
    if (typeof source !== "string")
      throw new TypeError("source must be a string");
    return null;
  }
  const { start, end } = validateSourceRange(source, rangeDocument);
  if (splitsSurrogatePair(source, start) || splitsSurrogatePair(source, end)) {
    throw new RangeError(
      "replacement boundaries must not split a surrogate pair",
    );
  }
  const { prefix, indent } = rangeLineContext(source, start);
  const replacement = printRangeBuffer(
    inputBuffer(rangeDocument.docBuffer),
    prefix,
    indent,
    encodePrintConfig(options),
  );
  return replacement === source.slice(start, end)
    ? null
    : { start, end, replacement };
}

function splitsSurrogatePair(source, offset) {
  const before = source.charCodeAt(offset - 1);
  const after = source.charCodeAt(offset);
  return (
    before >= 0xd800 && before <= 0xdbff && after >= 0xdc00 && after <= 0xdfff
  );
}

function inputBuffer(buffer) {
  if (!(buffer instanceof Uint8Array)) {
    throw new TypeError("buffer must be a Uint8Array");
  }
  // Wasm copies input into its memory. Native must snapshot mutable input.
  if (wasmBinding) return buffer;
  const input = new Uint8Array(buffer.byteLength);
  input.set(buffer);
  return input;
}
