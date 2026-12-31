const stateKey = Symbol("decode result state");

function readSlot(result, index) {
  if (result === null || typeof result !== "object") {
    throw new TypeError("Incompatible DecodeResult receiver");
  }
  const state = result[stateKey];
  if (state === undefined) {
    throw new TypeError("Incompatible DecodeResult receiver");
  }
  const value = state[index];
  return typeof value === "function" ? (state[index] = value()) : value;
}

// Keep the accessors shared across parses so V8's old-generation accessor
// metadata never retains per-parse closures or cached ASTs, and use
// Object.create so instances keep a fast in-object map instead of transitioning
// through Object.defineProperties into dictionary mode.
const descriptors = {
  ...Object.getOwnPropertyDescriptors({
    get program() {
      return readSlot(this, 0);
    },
    get comments() {
      return readSlot(this, 1);
    },
    get diagnostics() {
      return readSlot(this, 2);
    },
    get module() {
      return readSlot(this, 3);
    },
  }),
  [stateKey]: { writable: true },
};

const semanticDescriptors = {
  ...descriptors,
  ...Object.getOwnPropertyDescriptors({
    get semantic() {
      return readSlot(this, 4);
    },
  }),
};

export function createDecodeResult(program, comments, diagnostics, module) {
  const result = Object.create(Object.prototype, descriptors);
  result[stateKey] = [program, comments, diagnostics, module];
  return result;
}

export function createSemanticDecodeResult(
  program,
  comments,
  diagnostics,
  module,
  semantic,
) {
  const result = Object.create(Object.prototype, semanticDescriptors);
  result[stateKey] = [program, comments, diagnostics, module, semantic];
  return result;
}

export function emptyRecords() {
  return [];
}
