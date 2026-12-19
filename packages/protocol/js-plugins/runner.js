// Internal SWC Next transport; these APIs and formats do not follow semver.
import { createWalker, merge } from "@swc-next/walker";
import { createContextWalker } from "@swc-next/walker/internal";
import { encodeBuffer } from "../ast/encode.js";
import { decode } from "../ast/decode.js";
import { createRoundtripMetadata } from "../ast/roundtrip.js";
import { createSemantic } from "../semantic/view.js";
import { hasSourceMap } from "../transform.js";

const AFTER_PARSE = 1;
const BEFORE_CODEGEN = 2;
const PASS_FLAG_SEMANTIC = 1 << 0;

/**
 * Merge non-semantic plugins in the same stage into a single plugin that runs
 * in one walk. Throws a `TypeError` if any plugin sets `semantic: true` or if
 * plugins belong to different stages.
 */
export function mergePlugins(plugins) {
  if (!Array.isArray(plugins)) throw new TypeError("plugins must be an array");

  let stage;
  const names = [];
  const visitors = [];
  for (let index = 0; index < plugins.length; index++) {
    const path = `plugins[${index}]`;
    if (!(index in plugins)) {
      throw new TypeError(`${path} must be a plain object`);
    }
    const plugin = plugins[index];
    validatePlugin(plugin, path);
    if (plugin.semantic === true) {
      throw new TypeError(`Cannot merge plugin "${plugin.name}" with semantic: true`);
    }
    const pluginStage = plugin.stage ?? "afterParse";
    if (stage === undefined) {
      stage = pluginStage;
    } else if (stage !== pluginStage) {
      throw new TypeError(
        `Cannot merge plugins with different stages: "${stage}" and "${pluginStage}"`,
      );
    }
    names.push(plugin.name);
    visitors.push(plugin.visitor);
  }

  return {
    name: names.length > 0 ? names.join("+") : "merged",
    stage: stage ?? "afterParse",
    visitor: merge(visitors),
  };
}

/**
 * Validate plugins, partition each stage into passes (starting a new pass
 * whenever a `semantic: true` plugin needs fresh scope analysis, while letting
 * following non-semantic plugins in the same stage share that pass), and encode
 * the pass plan for Rust.
 *
 * Returns `null` when `plugins` is absent or empty, allowing callers to take
 * the direct Rust fast path with zero AST transfer.
 */
export function createJsPluginRunner(plugins) {
  if (plugins === undefined) return null;
  if (!Array.isArray(plugins)) throw new TypeError("plugins must be an array");

  const afterParsePlugins = [];
  const beforeCodegenPlugins = [];
  for (let index = 0; index < plugins.length; index++) {
    const path = `plugins[${index}]`;
    if (!(index in plugins)) {
      throw new TypeError(`${path} must be a plain object`);
    }
    const plugin = plugins[index];
    validatePlugin(plugin, path);
    const bucket =
      (plugin.stage ?? "afterParse") === "afterParse"
        ? afterParsePlugins
        : beforeCodegenPlugins;
    bucket.push(plugin);
  }

  const afterParsePasses = compileStagePasses(afterParsePlugins, AFTER_PARSE);
  const beforeCodegenPasses = compileStagePasses(beforeCodegenPlugins, BEFORE_CODEGEN);
  const passes = afterParsePasses.concat(beforeCodegenPasses);
  if (passes.length === 0) return null;

  const plan = encodePluginPlan(afterParsePasses.length, beforeCodegenPasses.length, passes);
  return new JsPluginRunner(plan, passes);
}

class JsPluginRunner {
  constructor(plan, passes) {
    this.plan = plan;
    this.passes = passes;
  }

  run(transformSyncBinding, source, encodedSource, config) {
    const sourceBytes = encodedSource.slice();
    const recordParameterSpans = hasSourceMap(config);
    let pluginFailure;

    const onPass = (passIndex, astBuffer, semanticBuffer) => {
      try {
        const pass = this.passes[passIndex];
        if (pass === undefined) {
          throw new RangeError(`invalid JavaScript plugin pass index: ${passIndex}`);
        }
        const isBeforeCodegen = pass.stage === BEFORE_CODEGEN;
        const metadata = createRoundtripMetadata({
          parameterSpans: recordParameterSpans,
          pureCalls: isBeforeCodegen,
        });

        let createUserContext;
        if (pass.semantic) {
          if (semanticBuffer === undefined) {
            throw new TypeError(`missing semantic buffer for plugin pass ${passIndex}`);
          }
          const semantic = createSemantic(semanticBuffer);
          metadata.semantic = {
            nodeSemantic: semantic.raw.nodeSemantic,
            nodesById: semantic.nodesById,
            nodeNames: semantic.nodeNames,
          };
          createUserContext = (ctx) => new SemanticWalkContext(ctx, semantic);
        }

        const { program } = decode(astBuffer, source, {
          transformed: isBeforeCodegen,
          sourceBytes: isBeforeCodegen ? sourceBytes : undefined,
          metadata,
        });
        if (pass.semantic) {
          pass.semanticWalker.walk(program, undefined, createUserContext);
        }
        for (let i = 0; i < pass.walkers.length; i++) {
          pass.walkers[i].walk(program);
        }
        return encodeBuffer(program, {
          source,
          sourceByteLength: sourceBytes.byteLength,
          metadata,
          incomingBuffer: astBuffer,
        });
      } catch (error) {
        pluginFailure = { error };
        throw error;
      }
    };

    try {
      return transformSyncBinding(sourceBytes, source.length, config, this.plan, onPass);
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

class SemanticWalkContext {
  #base;
  #semantic;
  #cachedNode = null;
  #cachedScope = null;

  constructor(base, semantic) {
    this.#base = base;
    this.#semantic = semantic;
  }

  get node() {
    return this.#base.node;
  }

  get parent() {
    return this.#base.parent;
  }

  get key() {
    return this.#base.key;
  }

  get index() {
    return this.#base.index;
  }

  get state() {
    return this.#base.state;
  }

  get scope() {
    const current = this.#base.node;
    if (current !== this.#cachedNode) {
      this.#cachedNode = current;
      this.#cachedScope = resolveCurrentScope(this.#semantic, current, this.#base);
    }
    return this.#cachedScope;
  }

  referenceOf(node) {
    return this.#semantic.referenceOf(node);
  }

  bindingOf(node) {
    return this.#semantic.bindingOf(node);
  }

  ancestors() {
    return this.#base.ancestors();
  }

  skip() {
    return this.#base.skip();
  }

  stop() {
    return this.#base.stop();
  }

  replace(node) {
    return this.#base.replace(node);
  }

  remove() {
    return this.#base.remove();
  }

  insertBefore(nodes) {
    return this.#base.insertBefore(nodes);
  }

  insertAfter(nodes) {
    return this.#base.insertAfter(nodes);
  }
}

function resolveCurrentScope(semantic, node, ctx) {
  const ownScope = semantic.ownScopeOf(node);
  if (ownScope !== null) return ownScope;
  const ref = semantic.referenceOf(node);
  if (ref !== null) return ref.scope;
  const binding = semantic.bindingOf(node);
  if (binding !== null) return binding.scope;
  const ancestors = ctx.ancestors();
  // `FunctionDeclaration.id` and `ClassDeclaration.id` bind in the outer scope,
  // not inside the scope created by their parent declaration.
  let start = ancestors.length - 1;
  if (
    start >= 0 &&
    ctx.key === "id" &&
    (ancestors[start].type === "FunctionDeclaration" ||
      ancestors[start].type === "ClassDeclaration")
  ) {
    start--;
  }
  for (let i = start; i >= 0; i--) {
    const scope = semantic.ownScopeOf(ancestors[i]);
    if (scope !== null) return scope;
  }
  return semantic.rootScope;
}

function compileStagePasses(plugins, stage) {
  const passes = [];
  let current = null;

  for (let i = 0; i < plugins.length; i++) {
    const plugin = plugins[i];
    if (plugin.semantic === true) {
      current = {
        stage,
        semantic: true,
        semanticWalker: createContextWalker(plugin.visitor),
        walkers: [],
      };
      passes.push(current);
    } else {
      if (current === null) {
        current = {
          stage,
          semantic: false,
          semanticWalker: null,
          walkers: [],
        };
        passes.push(current);
      }
      current.walkers.push(createWalker(plugin.visitor));
    }
  }

  return passes;
}

function encodePluginPlan(afterParseCount, beforeCodegenCount, passes) {
  if (afterParseCount > 0xffff || beforeCodegenCount > 0xffff) {
    throw new RangeError("too many JavaScript plugin passes");
  }
  const plan = new Uint8Array(4 + passes.length);
  plan[0] = afterParseCount & 0xff;
  plan[1] = (afterParseCount >>> 8) & 0xff;
  plan[2] = beforeCodegenCount & 0xff;
  plan[3] = (beforeCodegenCount >>> 8) & 0xff;
  for (let i = 0; i < passes.length; i++) {
    plan[4 + i] = passes[i].semantic ? PASS_FLAG_SEMANTIC : 0;
  }
  return plan;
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
    if (key !== "name" && key !== "stage" && key !== "semantic" && key !== "visitor") {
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
  if (plugin.semantic !== undefined && typeof plugin.semantic !== "boolean") {
    throw new TypeError(`${path}.semantic must be a boolean`);
  }
  if (
    plugin.visitor === null ||
    typeof plugin.visitor !== "object" ||
    Array.isArray(plugin.visitor)
  ) {
    throw new TypeError(`${path}.visitor must be an object`);
  }
}
