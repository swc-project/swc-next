// Internal SWC Next transport; these APIs and formats do not follow semver.
import { createWalker } from "@swc-next/walker";
import { encode } from "../ast/encode.js";
import { decode } from "../ast/decode.js";
import { createRoundtripMetadata } from "../ast/roundtrip.js";
import { hasSourceMap } from "../transform.js";

const AFTER_PARSE = 1;
const BEFORE_CODEGEN = 2;
const HEADER_FLAGS_OFFSET = 32;
const HEADER_LANG_SHIFT = 2;
const HEADER_LANG_MASK = 7 << HEADER_LANG_SHIFT;

/**
 * Validate plugins and compile only stages that have at least one plugin.
 *
 * Returns `null` when `plugins` is absent or empty, allowing callers to take
 * the direct Rust fast path with zero AST transfer.
 */
export function createJsPluginRunner(plugins) {
  if (plugins === undefined) return null;
  if (!Array.isArray(plugins)) throw new TypeError("plugins must be an array");
  const stages = { afterParse: [], beforeCodegen: [] };
  for (let index = 0; index < plugins.length; index++) {
    const path = `plugins[${index}]`;
    if (!(index in plugins)) {
      throw new TypeError(`${path} must be a plain object`);
    }
    const plugin = plugins[index];
    validatePlugin(plugin, path);
    stages[plugin.stage ?? "afterParse"].push(plugin.visitor);
  }
  const afterParse = compileStage(stages.afterParse);
  const beforeCodegen = compileStage(stages.beforeCodegen);
  const stageMask = (afterParse ? AFTER_PARSE : 0) | (beforeCodegen ? BEFORE_CODEGEN : 0);
  return stageMask === 0 ? null : new JsPluginRunner(stageMask, afterParse, beforeCodegen);
}

class JsPluginRunner {
  constructor(stages, afterParse, beforeCodegen) {
    this.stages = stages;
    this.afterParse = afterParse;
    this.beforeCodegen = beforeCodegen;
  }

  run(transformSyncBinding, source, encodedSource, config) {
    const sourceBytes = encodedSource.slice();
    const afterParseMetadata =
      (this.stages & AFTER_PARSE) !== 0
        ? createRoundtripMetadata({
            parameterSpans: hasSourceMap(config),
          })
        : undefined;
    const beforeCodegenMetadata =
      (this.stages & BEFORE_CODEGEN) !== 0
        ? createRoundtripMetadata({
            parameterSpans: hasSourceMap(config),
            pureCalls: true,
          })
        : undefined;
    let pluginFailure;
    const onStage = (stage, buffer) => {
      try {
        const isBeforeCodegen = stage === BEFORE_CODEGEN;
        const metadata = isBeforeCodegen ? beforeCodegenMetadata : afterParseMetadata;
        const { program } = decode(buffer, source, {
          sourceBytes: isBeforeCodegen ? sourceBytes : undefined,
          metadata,
        });
        (stage === AFTER_PARSE ? this.afterParse : this.beforeCodegen).walk(program);
        const parts = encode(program, {
          sourceByteLength: sourceBytes.byteLength,
          metadata,
        });
        preserveHeaderLang(buffer, parts[0]);
        return joinAstParts(parts);
      } catch (error) {
        pluginFailure = { error };
        throw error;
      }
    };
    try {
      return transformSyncBinding(sourceBytes, source.length, config, this.stages, onStage);
    } catch (error) {
      if (pluginFailure !== undefined) throw pluginFailure.error;
      throw new TypeError(error?.message ?? String(error));
    }
  }

  throwIfErrors(diagnostics, source, filename) {
    const diagnostic = diagnostics.find((item) => item.severity === "error");
    if (diagnostic === undefined) return;
    const { line, column } = utf16OffsetToLineColumn(source, diagnostic.start);
    const error = new SyntaxError(
      `${filename ?? "input.js"}:${line}:${column}: ${diagnostic.message}`,
    );
    error.diagnostics = diagnostics;
    throw error;
  }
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

function preserveHeaderLang(incoming, outgoingHeader) {
  const incomingLang =
    (new DataView(incoming.buffer, incoming.byteOffset, incoming.byteLength).getUint32(
      HEADER_FLAGS_OFFSET,
      true,
    ) &
      HEADER_LANG_MASK) >>
    HEADER_LANG_SHIFT;
  const outView = new DataView(
    outgoingHeader.buffer,
    outgoingHeader.byteOffset,
    outgoingHeader.byteLength,
  );
  const outFlags = outView.getUint32(HEADER_FLAGS_OFFSET, true);
  const outIsTs = ((outFlags & HEADER_LANG_MASK) >> HEADER_LANG_SHIFT) === 1;
  let lang = incomingLang;
  if (outIsTs) {
    if (lang === 0) lang = 1;
    else if (lang === 2) lang = 3;
  }
  outView.setUint32(
    HEADER_FLAGS_OFFSET,
    (outFlags & ~HEADER_LANG_MASK) | (lang << HEADER_LANG_SHIFT),
    true,
  );
}

function joinAstParts([header, spans, kinds, flags, payloads, extra, strings]) {
  const payloadStart =
    (header.length + spans.length + kinds.length + flags.length + 7) & ~7;
  const totalLength = (payloadStart + payloads.length + extra.length + strings.length + 3) & ~3;
  const bytes = new Uint8Array(totalLength);
  let offset = 0;
  for (const part of [header, spans, kinds, flags]) {
    bytes.set(part, offset);
    offset += part.length;
  }
  offset = payloadStart;
  for (const part of [payloads, extra, strings]) {
    bytes.set(part, offset);
    offset += part.length;
  }
  return bytes;
}

function compileStage(visitors) {
  if (visitors.length === 0) return null;
  return createWalker(visitors);
}

function isPlainObject(value) {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return false;
  const prototype = Object.getPrototypeOf(value);
  return (
    prototype === Object.prototype ||
    prototype === null ||
    Object.getPrototypeOf(prototype) === null
  );
}

function validatePlugin(plugin, path) {
  if (!isPlainObject(plugin)) {
    throw new TypeError(`${path} must be a plain object`);
  }
  for (const key of Object.getOwnPropertyNames(plugin)) {
    if (key !== "name" && key !== "stage" && key !== "visitor") {
      throw new TypeError(`Unsupported option ${path}.${key}`);
    }
  }
  const symbols = Object.getOwnPropertySymbols(plugin);
  if (symbols.length !== 0) {
    throw new TypeError(`Unsupported option ${path}.${String(symbols[0])}`);
  }
  if (typeof plugin.name !== "string" || plugin.name.length === 0) {
    throw new TypeError(`${path}.name must be a non-empty string`);
  }
  if (
    plugin.stage !== undefined &&
    plugin.stage !== "afterParse" &&
    plugin.stage !== "beforeCodegen"
  ) {
    throw new TypeError(`${path}.stage must be "afterParse" or "beforeCodegen"`);
  }
  if (
    plugin.visitor === null ||
    typeof plugin.visitor !== "object" ||
    Array.isArray(plugin.visitor)
  ) {
    throw new TypeError(`${path}.visitor must be an object`);
  }
}
