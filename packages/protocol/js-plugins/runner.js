// Internal SWC Next transport; these APIs and formats do not follow semver.
import { createWalker } from "@swc-next/walker";
import { encodeBuffer } from "../ast/encode.js";
import { decode } from "../ast/decode.js";
import { createRoundtripMetadata } from "../ast/roundtrip.js";
import { hasSourceMap } from "../transform.js";

const AFTER_PARSE = 1;
const BEFORE_CODEGEN = 2;
const PASS_FLAG_SEMANTIC = 1 << 0;

/**
 * Validate plugins, partition each stage into passes (merging consecutive
 * non-semantic plugins and isolating each `semantic: true` plugin into its own
 * pass), and encode the pass plan for Rust.
 *
 * Returns `null` when `plugins` is absent or empty, allowing callers to take
 * the direct Rust fast path with zero AST transfer.
 */
export function createJsPluginRunner(plugins, createSemantic) {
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

  const hasSemanticPass = passes.some((pass) => pass.semantic);
  if (hasSemanticPass && typeof createSemantic !== "function") {
    throw new TypeError("createSemantic factory is required for semantic plugins");
  }

  const plan = encodePluginPlan(afterParsePasses.length, beforeCodegenPasses.length, passes);
  return new JsPluginRunner(plan, passes, createSemantic);
}

class JsPluginRunner {
  constructor(plan, passes, createSemantic) {
    this.plan = plan;
    this.passes = passes;
    this.createSemantic = createSemantic;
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

        if (pass.semantic) {
          if (semanticBuffer === undefined) {
            throw new TypeError(`missing semantic buffer for plugin pass ${passIndex}`);
          }
          const nodesById = [];
          const nodeIds = new WeakMap();
          const nodeNames = [];
          const semantic = this.createSemantic(semanticBuffer, {
            resolver: {
              getNode: (nodeId) => nodesById[nodeId],
              getNodeId: (node) => nodeIds.get(node),
              getNodeName: (nodeId) => nodeNames[nodeId],
            },
          });
          metadata.semantic = {
            nodeSemantic: semantic.raw.nodeSemantic,
            nodesById,
            nodeIds,
            nodeNames,
          };

          const { program } = decode(astBuffer, source, {
            transformed: isBeforeCodegen,
            sourceBytes: isBeforeCodegen ? sourceBytes : undefined,
            metadata,
          });
          pass.walker.walk(program, new SemanticWalkContext(semantic));
          return encodeBuffer(program, {
            source,
            sourceByteLength: sourceBytes.byteLength,
            metadata,
            incomingBuffer: astBuffer,
          });
        }

        const { program } = decode(astBuffer, source, {
          transformed: isBeforeCodegen,
          sourceBytes: isBeforeCodegen ? sourceBytes : undefined,
          metadata,
        });
        pass.walker.walk(program);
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
  constructor(semantic) {
    this._semantic = semantic;
    this._raw = null;
    this._node = null;
    this._scope = undefined;
  }

  _bind(raw, node) {
    this._raw = raw;
    this._node = node;
    this._scope = undefined;
  }

  _unbind() {
    this._raw = null;
    this._node = null;
    this._scope = undefined;
  }

  get node() {
    return this._raw.node;
  }

  get parent() {
    return this._raw.parent;
  }

  get key() {
    return this._raw.key;
  }

  get index() {
    return this._raw.index;
  }

  get state() {
    return undefined;
  }

  get scope() {
    if (this._scope === undefined) {
      this._scope = resolveCurrentScope(this._semantic, this._node, this._raw);
    }
    return this._scope;
  }

  bindingOf(node) {
    return this._semantic.bindingOf(node);
  }

  ancestors() {
    return this._raw.ancestors();
  }

  skip() {
    return this._raw.skip();
  }

  stop() {
    return this._raw.stop();
  }

  replace(node) {
    return this._raw.replace(node);
  }

  remove() {
    return this._raw.remove();
  }

  insertBefore(nodes) {
    return this._raw.insertBefore(nodes);
  }

  insertAfter(nodes) {
    return this._raw.insertAfter(nodes);
  }
}

function resolveCurrentScope(semantic, node, rawCtx) {
  const ownScope = semantic.ownScopeOf(node);
  if (ownScope !== null) return ownScope;
  const ref = semantic.referenceOf(node);
  if (ref !== null) return ref.scope;
  const binding = semantic.bindingOf(node);
  if (binding !== null) return binding.scope;
  const ancestors = rawCtx.ancestors();
  // `FunctionDeclaration.id` and `ClassDeclaration.id` bind in the outer scope,
  // not inside the scope created by their parent declaration.
  let start = ancestors.length - 1;
  if (
    start >= 0 &&
    rawCtx.key === "id" &&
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
  let pending = [];

  for (let i = 0; i < plugins.length; i++) {
    const plugin = plugins[i];
    if (plugin.semantic === true) {
      if (pending.length > 0) {
        passes.push({ stage, semantic: false, walker: createWalker(pending) });
        pending = [];
      }
      passes.push({
        stage,
        semantic: true,
        walker: createWalker(wrapSemanticVisitor(plugin.visitor)),
      });
    } else {
      pending.push(plugin.visitor);
    }
  }

  if (pending.length > 0) {
    passes.push({ stage, semantic: false, walker: createWalker(pending) });
  }
  return passes;
}

function wrapSemanticVisitor(visitor) {
  const wrapped = {};
  for (const key of Object.keys(visitor)) {
    const hook = visitor[key];
    if (typeof hook === "function") {
      wrapped[key] = wrapSemanticHandler(hook);
    } else if (hook !== null && typeof hook === "object" && !Array.isArray(hook)) {
      const next = {};
      for (const phase of Object.keys(hook)) {
        const fn = hook[phase];
        next[phase] = typeof fn === "function" ? wrapSemanticHandler(fn) : fn;
      }
      wrapped[key] = next;
    } else {
      wrapped[key] = hook;
    }
  }
  return wrapped;
}

function wrapSemanticHandler(handler) {
  return function semanticHandler(node, rawCtx) {
    const semCtx = rawCtx.state;
    semCtx._bind(rawCtx, node);
    try {
      return handler(node, semCtx);
    } finally {
      semCtx._unbind();
    }
  };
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
