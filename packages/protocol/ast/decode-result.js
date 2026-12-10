const programKey = Symbol("program");
const commentsKey = Symbol("comments");
const diagnosticsKey = Symbol("diagnostics");

function readSlot(result, key) {
  if (result === null || typeof result !== "object" || !(key in result)) {
    throw new TypeError("Incompatible DecodeResult receiver");
  }
  const value = result[key];
  return typeof value === "function" ? (result[key] = value()) : value;
}

// Keep the accessors shared across parses so V8's old-generation accessor
// metadata never retains per-parse closures or cached ASTs, and use
// Object.create so instances keep a fast in-object map instead of transitioning
// through Object.defineProperties into dictionary mode.
const descriptors = {
  ...Object.getOwnPropertyDescriptors({
    get program() {
      return readSlot(this, programKey);
    },
    get comments() {
      return readSlot(this, commentsKey);
    },
    get diagnostics() {
      return readSlot(this, diagnosticsKey);
    },
  }),
  [programKey]: { writable: true },
  [commentsKey]: { writable: true },
  [diagnosticsKey]: { writable: true },
};

export function createDecodeResult(program, comments, diagnostics) {
  const result = Object.create(Object.prototype, descriptors);
  result[programKey] = program;
  result[commentsKey] = comments;
  result[diagnosticsKey] = diagnostics;
  return result;
}

export function emptyRecords() {
  return [];
}
