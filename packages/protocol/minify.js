// Internal SWC Next transport; these APIs and formats do not follow semver.
// Keep in sync with crates/swc/src/js/minifier/bridge.rs.
import { storage } from "./buffer.js";
import { encodeGeneratorConfig } from "./generator.js";

const encoder = new TextEncoder();
const empty = new Uint8Array();
const comments = ["all", "none"];

const targets = [
  "es5", "es2015", "es2016", "es2017", "es2018", "es2019", "es2020",
  "es2021", "es2022", "es2023", "es2024", "es2025", "es2026", "esnext",
];

const minifyApiKeys = new Set([
  "filename",
  "sourceMap",
  "inputSourceMap",
  "comments",
  "minifier",
  "generator",
  "target",
]);
const generatorKeys = new Set(["asciiOnly", "inlineScript", "minify"]);
const minifierKeys = new Set(["compress", "mangle", "target"]);
// Optional booleans of the compress options, in the order of the Rust decoder.
const compressFlags = [
  "arrows",
  "blocks",
  "booleans",
  "collapseVars",
  "comparisons",
  "conditionals",
  "constToLet",
  "deadCode",
  "directives",
  "dropConsole",
  "dropDebugger",
  "evaluate",
  "globalDefs",
  "hoistFuns",
  "hoistVars",
  "ifReturn",
  "iifeParams",
  "inline",
  "joinVars",
  "keepClassNames",
  "keepFargs",
  "keepFnNames",
  "loops",
  "negateIife",
  "pristineGlobals",
  "properties",
  "reduceFuncs",
  "reduceVars",
  "sequences",
  "sideEffects",
  "typeofs",
  "topLevel",
  "unused",
];
const compressKeys = new Set([...compressFlags, "defines", "pureFuncs"]);
const mangleKeys = new Set(["keepClassNames", "keepFnNames", "props", "reserved", "topLevel"]);
const propsKeys = new Set(["builtins", "keepQuoted", "regex", "reserved", "undeclared"]);

function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function assertObject(value, name) {
  if (!isPlainObject(value)) throw new TypeError(`${name} must be an object`);
}

function assertKnownKeys(value, allowed, name) {
  for (const key of Object.keys(value)) {
    if (!allowed.has(key)) throw new TypeError(`Unknown ${name} option: ${key}`);
  }
}

function boolean(value, name) {
  if (value == null) return 0;
  if (typeof value !== "boolean") throw new TypeError(`${name} must be a boolean`);
  return value ? 2 : 1;
}

function string(value, name) {
  if (value == null) return null;
  if (typeof value !== "string") throw new TypeError(`${name} must be a string`);
  return value;
}

function strings(value, name) {
  if (value == null) return null;
  if (!Array.isArray(value)) throw new TypeError(`${name} must be an array of strings`);
  for (let i = 0; i < value.length; i++) {
    if (typeof value[i] !== "string") throw new TypeError(`${name} must be an array of strings`);
  }
  return value;
}

function enumeration(value, values, name) {
  if (value == null) return 0;
  const index = values.indexOf(value);
  if (index < 0) throw new TypeError(`Invalid ${name}`);
  return index + 1;
}

function boolOrObject(value, name) {
  if (value == null) return 0;
  if (typeof value === "boolean") return value ? 2 : 1;
  if (isPlainObject(value)) return 3;
  throw new TypeError(`${name} must be a boolean or an object`);
}

// Scratch storage larger than this, which an `inputSourceMap` needs, is
// released after each call instead of being kept for the next one.
const maxRetainedSize = 1 << 20;

let buffer = empty;
let view;
let offset = 0;

function releaseLargeStorage() {
  if (buffer.length <= maxRetainedSize) return;
  buffer = empty;
  view = undefined;
}

function ensure(extra) {
  const needed = offset + extra;
  if (buffer.length >= needed) return;
  const next = storage(Math.max(needed, buffer.length * 2, 256));
  if (offset > 0) next.set(buffer.subarray(0, offset));
  buffer = next;
  view = new DataView(buffer.buffer);
}

function writeU8(value) {
  ensure(1);
  buffer[offset++] = value;
}

function writeU16(value) {
  ensure(2);
  view.setUint16(offset, value, true);
  offset += 2;
}

function writeU32(value) {
  ensure(4);
  view.setUint32(offset, value, true);
  offset += 4;
}

function writeF64(value) {
  ensure(8);
  view.setFloat64(offset, value, true);
  offset += 8;
}

function writeString(value) {
  ensure(4 + value.length * 3);
  const { written } = encoder.encodeInto(value, buffer.subarray(offset + 4));
  view.setUint32(offset, written, true);
  offset += 4 + written;
}

function writeStrings(values) {
  writeU32(values.length);
  for (let i = 0; i < values.length; i++) writeString(values[i]);
}

function writeCompressConfig(compress) {
  assertKnownKeys(compress, compressKeys, "minifier.compress");
  for (let word = 0; word < compressFlags.length; word += 16) {
    let bits = 0;
    const end = Math.min(word + 16, compressFlags.length);
    for (let i = word; i < end; i++) {
      const key = compressFlags[i];
      bits |= boolean(compress[key], `minifier.compress.${key}`) << ((i - word) * 2);
    }
    writeU32(bits >>> 0);
  }

  let defines = null;
  if (compress.defines != null) {
    assertObject(compress.defines, "minifier.compress.defines");
    defines = Object.entries(compress.defines);
    for (let i = 0; i < defines.length; i++) {
      const [key, value] = defines[i];
      if (value !== null && !["boolean", "number", "string"].includes(typeof value)) {
        throw new TypeError(
          `minifier.compress.defines["${key}"] must be null, a boolean, a number, or a string`,
        );
      }
    }
  }
  const pureFuncs = strings(compress.pureFuncs, "minifier.compress.pureFuncs");
  writeU8((defines != null ? 0x1 : 0) | (pureFuncs != null ? 0x2 : 0));

  if (defines != null) {
    writeU32(defines.length);
    for (let i = 0; i < defines.length; i++) {
      const [key, value] = defines[i];
      writeString(key);
      if (value === null) {
        writeU8(0);
      } else if (typeof value === "boolean") {
        writeU8(value ? 2 : 1);
      } else if (typeof value === "number") {
        writeU8(3);
        writeF64(value);
      } else {
        writeU8(4);
        writeString(value);
      }
    }
  }
  if (pureFuncs != null) writeStrings(pureFuncs);
}

function writeManglePropsConfig(props) {
  assertKnownKeys(props, propsKeys, "minifier.mangle.props");
  const regex = string(props.regex, "minifier.mangle.props.regex");
  const reserved = strings(props.reserved, "minifier.mangle.props.reserved");
  writeU8(
    boolean(props.builtins, "minifier.mangle.props.builtins") |
      (boolean(props.keepQuoted, "minifier.mangle.props.keepQuoted") << 2) |
      (boolean(props.undeclared, "minifier.mangle.props.undeclared") << 4) |
      (regex != null ? 0x40 : 0) |
      (reserved != null ? 0x80 : 0),
  );
  if (regex != null) writeString(regex);
  if (reserved != null) writeStrings(reserved);
}

function writeMangleConfig(mangle) {
  assertKnownKeys(mangle, mangleKeys, "minifier.mangle");
  const propsMode = boolOrObject(mangle.props, "minifier.mangle.props");
  const reserved = strings(mangle.reserved, "minifier.mangle.reserved");
  writeU16(
    boolean(mangle.keepClassNames, "minifier.mangle.keepClassNames") |
      (boolean(mangle.keepFnNames, "minifier.mangle.keepFnNames") << 2) |
      (boolean(mangle.topLevel, "minifier.mangle.topLevel") << 4) |
      (propsMode << 6) |
      (reserved != null ? 0x100 : 0),
  );
  if (reserved != null) writeStrings(reserved);
  if (propsMode === 3) writeManglePropsConfig(mangle.props);
}

function writeMinifierConfig(minifier) {
  assertKnownKeys(minifier, minifierKeys, "minifier");
  const compressMode = boolOrObject(minifier.compress, "minifier.compress");
  const mangleMode = boolOrObject(minifier.mangle, "minifier.mangle");
  const target = enumeration(minifier.target, targets, "minifier.target");
  writeU8(compressMode | (mangleMode << 2) | (target << 4));
  if (compressMode === 3) writeCompressConfig(minifier.compress);
  if (mangleMode === 3) writeMangleConfig(minifier.mangle);
}

/** Encode the complete JS minify configuration into reusable scratch storage.
 * The returned buffer is valid until the next call. Option getters and Proxy traps
 * must not reenter this encoder, including via any minifySync entry point.
 */
export function encodeMinifyApiOptions(options) {
  if (options == null) return empty;
  assertObject(options, "options");
  assertKnownKeys(options, minifyApiKeys, "minify");
  const generator = options.generator;
  if (generator != null) {
    assertObject(generator, "generator");
    assertKnownKeys(generator, generatorKeys, "generator");
  }
  const filename = string(options.filename, "filename");
  const inputSourceMap = string(options.inputSourceMap, "inputSourceMap");
  const minifier = options.minifier;
  if (minifier != null) assertObject(minifier, "minifier");

  const sourceMap = boolean(options.sourceMap, "sourceMap");
  // Only an output source map uses the input source map, so do not copy it
  // into the options otherwise.
  const sendsInputSourceMap = sourceMap === 2 && inputSourceMap != null;
  const flags =
    sourceMap |
    (enumeration(options.comments, comments, "comments") << 2) |
    (filename != null ? 0x10 : 0) |
    (minifier != null ? 0x20 : 0) |
    (enumeration(options.target, targets, "target") << 6) |
    (sendsInputSourceMap ? 0x400 : 0);
  const generatorConfig = encodeGeneratorConfig(generator);

  offset = 0;
  try {
    writeU32(1);
    writeU32(generatorConfig);
    writeU32(flags);
    if (filename != null) writeString(filename);
    if (sendsInputSourceMap) writeString(inputSourceMap);
    if (minifier != null) writeMinifierConfig(minifier);
    return buffer.subarray(0, offset);
  } finally {
    releaseLargeStorage();
  }
}
