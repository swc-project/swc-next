// Internal SWC Next transport; these APIs and formats do not follow semver.
// Keep in sync with crates/swc/src/js/bridge/output.rs.
const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
const utf8Slice = typeof Buffer !== "undefined" && typeof Buffer.prototype.utf8Slice === "function"
  ? Buffer.prototype.utf8Slice
  : function(start, end) { return decoder.decode(this.subarray(start, end)); };
const severities = ["error", "warning", "hint", "info"];

/** Decode a native fast-path result or a packed native/Wasm buffer. */
export function decodeJsOutput(buffer, source = "", filename) {
  if (typeof buffer === "string") return { code: buffer, diagnostics: [] };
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
      diagnostics: [],
    };
  }
  const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
  const codeLength = view.getUint32(0, true);
  const mappingsLength = view.getUint32(4, true);
  const namesCount = view.getUint32(8, true);
  const sourcesCount = view.getUint32(12, true);
  const count = view.getUint32(16, true);
  const code = utf8Slice.call(buffer, 20, 20 + codeLength);
  let offset = 20 + codeLength;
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
    let sources = [filename ?? "input.js"];
    let sourcesContent = [source];
    let ignoreList;
    if (sourcesCount !== 0xffffffff) {
      // The map is composed with an input source map.
      sources = new Array(sourcesCount);
      sourcesContent = new Array(sourcesCount);
      for (let i = 0; i < sourcesCount; i++) {
        sources[i] = readString();
        sourcesContent[i] = buffer[offset++] === 0 ? null : readString();
      }
      const ignoreCount = readU32();
      if (ignoreCount > 0) {
        ignoreList = new Array(ignoreCount);
        for (let i = 0; i < ignoreCount; i++) ignoreList[i] = readU32();
      }
    }
    map = { version: 3, sources, sourcesContent, names, mappings };
    if (ignoreList !== undefined) map.ignoreList = ignoreList;
  }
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
  return map === undefined ? { code, diagnostics } : { code, map, diagnostics };
}
