// Internal SWC Next transport; these APIs and formats do not follow semver.
import { createWalker } from "@swc-next/walker";
import { encodeBuffer } from "../ast/encode.js";
import { decode } from "../ast/decode.js";
import { createRoundtripMetadata } from "../ast/roundtrip.js";
import { hasSourceMap } from "../transform.js";

const AFTER_PARSE = 1;
const BEFORE_CODEGEN = 2;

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
          transformed: isBeforeCodegen,
          sourceBytes:
            isBeforeCodegen && sourceBytes.byteLength !== source.length
              ? sourceBytes
              : undefined,
          metadata,
        });
        (stage === AFTER_PARSE ? this.afterParse : this.beforeCodegen).walk(program);
        return encodeBuffer(program, {
          source,
          sourceByteLength: sourceBytes.byteLength,
          metadata,
          incomingBuffer: buffer,
        });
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

function compileStage(visitors) {
  if (visitors.length === 0) return null;
  return createWalker(visitors);
}

function isPlainObject(value) {
  if (value === null || typeof value !== "object") return false;
  const prototype = Object.getPrototypeOf(value);
  return (
    prototype === Object.prototype ||
    prototype === null ||
    (!Array.isArray(value) && Object.getPrototypeOf(prototype) === null)
  );
}

function validatePlugin(plugin, path) {
  if (!isPlainObject(plugin)) {
    throw new TypeError(`${path} must be a plain object`);
  }
  for (const key in plugin) {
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
