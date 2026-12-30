// Internal bridge option word; this API and format do not follow semver.
// Keep in sync with crates/swc/src/js/parser.rs.
import { decode, hasDiagnostics } from "./ast/decode.js";
import { throwIfErrors } from "./output.js";
import { createSemanticDecodeResult } from "./ast/decode-result.js";
import { createSemantic } from "./semantic/view.js";

export function encodeParserConfig(options) {
  if (options === undefined || options === null) return 0;
  if (typeof options !== "object" || Array.isArray(options)) {
    throw new TypeError("options must be an object");
  }

  let value = 1;
  const { sourceType, lang, preserveParens, comments, semanticErrors } = options;

  if (sourceType !== undefined && sourceType !== null) {
    if (sourceType === "module") value |= 1 << 1;
    else if (sourceType === "script") value |= 2 << 1;
    else if (sourceType === "commonjs") value |= 3 << 1;
    else if (sourceType === "unambiguous") value |= 4 << 1;
    else {
      throw new TypeError(
        "sourceType must be one of: module, script, commonjs, unambiguous",
      );
    }
  }

  if (lang !== undefined && lang !== null) {
    if (lang === "js") value |= 1 << 4;
    else if (lang === "ts") value |= 2 << 4;
    else if (lang === "jsx") value |= 3 << 4;
    else if (lang === "tsx") value |= 4 << 4;
    else if (lang === "dts") value |= 5 << 4;
    else if (lang === "mts") value |= 6 << 4;
    else if (lang === "cts") value |= 7 << 4;
    else {
      throw new TypeError("lang must be one of: js, ts, jsx, tsx, dts, mts, cts");
    }
  }

  if (preserveParens !== undefined && preserveParens !== null) {
    if (typeof preserveParens !== "boolean") {
      throw new TypeError("preserveParens must be a boolean");
    }
    value |= (preserveParens ? 2 : 1) << 7;
  }

  if (comments !== undefined && comments !== null) {
    if (comments === "all") value |= 1 << 9;
    else if (comments === "none") value |= 2 << 9;
    else {
      throw new TypeError("comments must be one of: all, none");
    }
  }

  if (semanticErrors !== undefined && semanticErrors !== null) {
    if (typeof semanticErrors !== "boolean") {
      throw new TypeError("semanticErrors must be a boolean");
    }
    value |= (semanticErrors ? 2 : 1) << 11;
  }

  return value >>> 0;
}

export function encodeParseApiOptions(options) {
  if (options === undefined || options === null) return 0;
  let value = encodeParserConfig(options);
  const { semantic } = options;
  if (semantic !== undefined && semantic !== null) {
    if (typeof semantic !== "boolean") {
      throw new TypeError("semantic must be a boolean");
    }
    value |= (semantic ? 2 : 1) << 13;
  }
  return value >>> 0;
}

function readHeaderU32(buffer, offset) {
  return (
    (buffer[offset] |
      (buffer[offset + 1] << 8) |
      (buffer[offset + 2] << 16) |
      (buffer[offset + 3] << 24)) >>>
    0
  );
}

/**
 * Decode a packed `[astLen: u32, semOffset: u32, astBytes..., pad..., semBytes...]`
 * buffer returned by `parseSync` when `semantic: true` is enabled.
 */
export function decodeWithSemantic(buffer, source, errorRecovery) {
  const astLen = readHeaderU32(buffer, 0);
  const semOffset = readHeaderU32(buffer, 4);
  const astBuffer = buffer.subarray(8, 8 + astLen);
  if (!errorRecovery && hasDiagnostics(astBuffer)) {
    throwIfErrors(decode(astBuffer, source).diagnostics, source);
  }

  let semantic = null;
  let decoded = null;
  const ensureDecoded = () => {
    if (decoded === null) {
      decoded = decode(astBuffer, source);
    }
    return decoded;
  };
  const ensureProgramWithSemantic = () => {
    if (semantic === null) {
      semantic = createSemantic(buffer.subarray(semOffset));
      decoded = decode(astBuffer, source, {
        metadata: {
          semantic: {
            nodeSemantic: semantic.raw.nodeSemantic,
            nodesById: semantic.nodesById,
            parentIds: semantic.parentIds,
            nodeNames: semantic.nodeNames,
          },
        },
      });
    }
    return decoded.program;
  };

  return createSemanticDecodeResult(
    ensureProgramWithSemantic,
    () => ensureDecoded().comments,
    () => ensureDecoded().diagnostics,
    () => {
      ensureProgramWithSemantic();
      return decoded.module;
    },
    () => {
      ensureProgramWithSemantic();
      return semantic;
    },
  );
}
