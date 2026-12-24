// Internal SWC Next transport; these APIs and formats do not follow semver.
// Keep in sync with crates/swc/src/js/bridge/output.rs.
const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
const utf8Slice = typeof Buffer !== "undefined" && typeof Buffer.prototype.utf8Slice === "function"
  ? Buffer.prototype.utf8Slice
  : function(start, end) { return decoder.decode(this.subarray(start, end)); };
const severities = ["error", "warning", "hint", "info"];

/** Decode a native fast-path result or a packed native/Wasm buffer. */
export function decodeJsOutput(buffer, source = "", filename, includeDiagnostics = true) {
  if (typeof buffer === "string") return { code: buffer };
  if (Array.isArray(buffer)) {
    return {
      code: buffer[0],
      map: {
        version: 3,
        sources: [filename ?? "input.js"],
        sourcesContent: [source],
        names: buffer[2],
        mappings: buffer[1],
      },
    };
  }
  const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
  const codeLength = view.getUint32(0, true);
  const mappingsLength = view.getUint32(4, true);
  const namesCount = view.getUint32(8, true);
  const count = view.getUint32(12, true);
  const code = utf8Slice.call(buffer, 16, 16 + codeLength);
  let offset = 16 + codeLength;
  const readU32 = () => { const value = view.getUint32(offset, true); offset += 4; return value; };
  const readString = () => {
    const length = readU32();
    const value = utf8Slice.call(buffer, offset, offset + length);
    offset += length;
    return value;
  };
  let map;
  if (mappingsLength !== 0xffffffff) {
    const mappings = utf8Slice.call(buffer, offset, offset + mappingsLength);
    offset += mappingsLength;
    const names = new Array(namesCount);
    for (let i = 0; i < namesCount; i++) names[i] = readString();
    map = {
      version: 3,
      sources: [filename ?? "input.js"],
      sourcesContent: [source],
      names,
      mappings,
    };
  }
  const output = map === undefined ? { code } : { code, map };
  if (count === 0) return output;
  const diagnostics = new Array(count);
  for (let i = 0; i < count; i++) {
    const severity = severities[buffer[offset++]];
    if (severity === undefined) throw new RangeError("Unknown diagnostic severity");
    const start = readU32();
    const end = readU32();
    const message = readString();
    const help = buffer[offset++] === 0 ? undefined : readString();
    const labels = new Array(readU32());
    for (let j = 0; j < labels.length; j++) labels[j] = { start: readU32(), end: readU32(), message: readString() };
    diagnostics[i] = help === undefined ? { severity, message, start, end, labels } : { severity, message, start, end, help, labels };
  }
  throwIfErrors(diagnostics, source, filename);
  if (includeDiagnostics) output.diagnostics = diagnostics;
  return output;
}

function utf16OffsetToLineColumn(source, offset) {
  const limit = Math.min(Math.max(offset, 0), source.length);
  let line = 1;
  let lineStart = 0;
  for (let i = 0; i < limit; i++) {
    const code = source.charCodeAt(i);
    if (code === 0x0d) {
      if (i + 1 < limit && source.charCodeAt(i + 1) === 0x0a) i++;
      line++;
      lineStart = i + 1;
    } else if (code === 0x0a || code === 0x2028 || code === 0x2029) {
      line++;
      lineStart = i + 1;
    }
  }
  return { line, column: limit - lineStart + 1 };
}

/** Throw a SyntaxError for the first error diagnostic, attaching all diagnostics. */
export function throwIfErrors(diagnostics, source = "", filename) {
  const diagnostic = diagnostics.find((item) => item.severity === "error");
  if (diagnostic === undefined) return;
  const { line, column } = utf16OffsetToLineColumn(source, diagnostic.start);
  const error = new SyntaxError(
    `${filename ?? "input.js"}:${line}:${column}: ${diagnostic.message}`,
  );
  error.diagnostics = diagnostics;
  throw error;
}
