// Internal SWC Next transport; use matching native/Wasm bindings.
// Keep in sync with crates/swc_formatter/src/{lib,js}.rs.
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const encoder = new TextEncoder();
const lineEnding = ["lineEnding", ["lf", "crlf", "cr"]];
const indentWidth = ["indentWidth", 64];
const layout = [
  ["lineWidth", 65535],
  ["indentStyle", ["tab", "space"]],
  indentWidth,
  lineEnding,
];
const docOptions = [
  indentWidth,
  lineEnding,
  ["semicolons", ["always", "as-needed"]],
  ["quoteStyle", ["double", "single"]],
  ["jsxQuoteStyle", ["double", "single"]],
  ["quoteProperties", ["as-needed", "consistent", "preserve"]],
  ["trailingCommas", ["all", "es5", "none"]],
  ["arrowParentheses", ["always", "as-needed"]],
  ["bracketSpacing", [false, true]],
  ["bracketSameLine", [false, true]],
  ["singleAttributePerLine", [false, true]],
  ["objectWrap", ["preserve", "collapse"]],
  ["experimentalOperatorPosition", ["end", "start"]],
  ["experimentalTernaries", [false, true]],
];

function encodeConfig(options, fields, first = 0) {
  if (options == null) return new Uint8Array();
  if (typeof options !== "object" || Array.isArray(options)) {
    throw new TypeError("options must be an object");
  }
  // Version u32, presence mask u32, line width u16, then one byte per field.
  const buffer = new Uint8Array(9 + first + fields.length);
  const view = new DataView(buffer.buffer);
  view.setUint32(0, 1, true);
  let mask = 0;
  for (let i = 0; i < fields.length; i++) {
    const index = first + i;
    const [name, domain] = fields[i];
    const value = options[name];
    if (value == null) continue;
    let encoded;
    if (typeof domain === "number") {
      if (!Number.isInteger(value) || value < 0 || value > domain) {
        throw new RangeError(`${name} must be between 0 and ${domain}`);
      }
      encoded = value;
    } else {
      encoded = domain.indexOf(value);
      if (encoded < 0) throw new TypeError(`Invalid ${name}`);
    }
    mask |= 1 << index;
    if (index === 0) view.setUint16(8, encoded, true);
    else buffer[9 + index] = encoded;
  }
  view.setUint32(4, mask, true);
  return buffer;
}

export function encodePrintConfig(options) {
  return encodeConfig(options, layout);
}

export function encodeFormatterConfig(options) {
  // Preserve v1 field positions for indentWidth and the JS syntax options.
  return encodeConfig(options, docOptions, 2);
}

export function validateSourceRange(source, range) {
  if (typeof source !== "string")
    throw new TypeError("source must be a string");
  if (range === null || typeof range !== "object") {
    throw new TypeError("range must be an object with start and end");
  }
  const { start, end } = range;
  if (
    !Number.isInteger(start) ||
    !Number.isInteger(end) ||
    start < 0 ||
    end < start ||
    end > source.length
  ) {
    throw new RangeError(
      "range must be an ordered pair of UTF-16 offsets within source",
    );
  }
  return { start, end };
}

/** Read the actual UTF-16 replacement bounds without decoding Doc instructions. */
export function decodeRangeRecord(records, sourceLength, sourceWhitespace) {
  if (records.length === 0) return null;
  const [record] = records;
  if (records.length !== 1 || record.byteLength !== 8)
    throw new Error("Invalid formatter range record");
  const view = new DataView(
    record.buffer,
    record.byteOffset,
    record.byteLength,
  );
  const start = view.getUint32(0, true);
  const end = view.getUint32(4, true);
  if (start >= end || end > sourceLength)
    throw new Error("Invalid formatter source range");
  return sourceWhitespace ? { start, end, sourceWhitespace } : { start, end };
}

/** Only the source line containing the start affects the replacement's layout. */
export function rangeLineContext(source, start, sourceWhitespace) {
  // CSS and markup can contain non-ASCII spaces as identifiers or text.
  const ascii = sourceWhitespace === "ascii";
  let lineStart = start;
  while (lineStart > 0) {
    const code = source.charCodeAt(lineStart - 1);
    if (code === 10 || code === 13) break;
    if (!ascii && (code === 0x2028 || code === 0x2029)) break;
    lineStart--;
  }
  const prefix = source.slice(lineStart, start);
  const indent = ascii
    ? /^\uFEFF*([ \t]*)/u.exec(prefix)[1]
    : prefix.match(/^\s*/u)[0].replace(/^\uFEFF+/u, "");
  return { prefix, indent };
}

/** Decode SWCD success or SWCE failure without constructing a printer Doc. */
export function decodeFormatDocOutput(buffer, source) {
  const invalid = () => new Error("Invalid formatter result buffer");
  if (!(buffer instanceof Uint8Array) || buffer.length < 8) throw invalid();
  const view = new DataView(
    buffer.buffer,
    buffer.byteOffset,
    buffer.byteLength,
  );
  if (view.getUint32(4, true) !== 0) throw invalid();
  const magic = view.getUint32(0, true);
  if (magic === 0x44435753) return { buffer };
  if (magic !== 0x45435753 || buffer.length < 16) throw invalid();
  const start = view.getUint32(8, true);
  const end = view.getUint32(12, true);
  const bytes = encoder.encode(source);
  if (start > end || end > bytes.length) throw invalid();
  return {
    error: {
      message: utf8.decode(buffer.subarray(16)),
      start: utf8.decode(bytes.subarray(0, start)).length,
      end: utf8.decode(bytes.subarray(0, end)).length,
    },
  };
}

export function decodePrintDocOutput(buffer) {
  const invalid = () => new Error("Invalid printer result buffer");
  if (!(buffer instanceof Uint8Array) || buffer.length < 1) throw invalid();
  if (buffer[0] === 0) return { formatted: utf8.decode(buffer.subarray(1)) };
  if (buffer[0] !== 1 || buffer.length < 9) throw invalid();
  const view = new DataView(
    buffer.buffer,
    buffer.byteOffset,
    buffer.byteLength,
  );
  const start = view.getUint32(1, true);
  const end = view.getUint32(5, true);
  const bytes = buffer.subarray(9);
  if (start > end || end > bytes.length) throw invalid();
  return {
    formatted: utf8.decode(bytes),
    cursorNodeStart: utf8.decode(bytes.subarray(0, start)).length,
    cursorNodeText: utf8.decode(bytes.subarray(start, end)),
  };
}
