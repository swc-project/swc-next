import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { runInNewContext } from "node:vm";
import * as core from "@swc-next/core";
import * as transformer from "@swc-next/transformer";
import { createWasmPluginLoader, instantiateWasmPlugin } from "@swc-next/protocol/js-plugins";
import * as binding from "../dist/binding.js";
import * as transformerBinding from "../../transformer/dist/binding.js";
import { descriptor, diagnostic, message, noop } from "./wasm-plugin-fixtures.js";

const noJspi = ["true", "error"].includes(process.env.NAPI_RS_FORCE_WASI) &&
  (!WebAssembly.Suspending || !WebAssembly.promising);

test("Wasm descriptors validate before loading", async () => {
  assert.deepEqual(await core.loadWasmPlugins([]), []);
  assert.throws(() => new core.LoadedWasmPlugin(), TypeError);
  await assert.rejects(core.loadWasmPlugins([{ ...descriptor("semantic"), semantic: true }]), TypeError);
  await assert.rejects(core.loadWasmPlugins([descriptor("source", () => noop)]), TypeError);
  await assert.rejects(core.loadWasmPlugins([descriptor("clamped", new Uint8ClampedArray(noop))]), TypeError);
  await assert.rejects(core.loadWasmPlugins([descriptor("data-view", new DataView(noop.buffer))]), TypeError);
  await assert.rejects(core.loadWasmPlugins([{ ...descriptor("visitor"), visitor: {} }]), TypeError);
  await assert.rejects(core.loadWasmPlugins([{ ...descriptor("options"), options: 1n }]), TypeError);
  assert.throws(() => core.transformSync("value;", { plugins: [descriptor("unloaded")] }), TypeError);
  assert.throws(() => core.transformSync("value;", { plugins: [{ type: "wasm", instance: 0, plugin_index: 0 }] }), TypeError);
  if (noJspi) await assert.rejects(core.loadWasmPlugins([descriptor("noop")]), /JSPI/);
});

test("Wasm plugin sources retain their byte range across realms", { skip: noJspi }, async () => {
  const [view, buffer] = runInNewContext(
    `const padded = new Uint8Array(noop.length + 2);
     padded.set(noop, 1);
     [padded.subarray(1, -1), Uint8Array.from(noop).buffer]`,
    { noop },
  );
  const plugins = await core.loadWasmPlugins([descriptor("view", view), descriptor("buffer", buffer)]);
  assert.equal(core.transformSync("value;", { plugins }).code, "value;\n");
});

test("Wasm descriptors require explicit trust before a batch reaches the binding", async t => {
  const load = t.mock.fn(() => Object.create(null));
  const loader = createWasmPluginLoader({ loadWasmPlugins: load });
  const missing = { name: "missing", source: noop };
  const trusted = descriptor("trusted");
  await assert.rejects(loader.loadWasmPlugins([missing]), TypeError);
  await assert.rejects(loader.loadWasmPlugins([trusted, { ...trusted, trusted: false }]), TypeError);
  await assert.rejects(loader.loadWasmPlugins([{ ...missing, trusted: "true" }]), TypeError);
  await assert.rejects(loader.loadWasmPlugins([Object.assign(Object.create({ trusted: true }), missing)]), TypeError);
  assert.equal(load.mock.callCount(), 0);

  const [implicit, explicit] = await loader.loadWasmPlugins([trusted, { ...trusted, semantic: false }]);
  assert.equal(implicit.semantic, false);
  assert.equal(explicit.semantic, false);
  assert.equal(load.mock.callCount(), 1);
});

test("loaded plugins share the instance from their own batch", async () => {
  const loader = createWasmPluginLoader({ loadWasmPlugins: () => Object.create(null) });
  const [first, second] = (await loader.loadWasmPlugins([descriptor("first"), descriptor("second")])).map(loader.readWasmPlugin);
  const [other] = (await loader.loadWasmPlugins([descriptor("other")])).map(loader.readWasmPlugin);
  assert.equal(first.instance, second.instance);
  assert.notEqual(first.instance, other.instance);
  assert.deepEqual([first.index, second.index, other.index], [0, 1, 0]);
});

test("plugin loading awaits one instantiation per batch without blocking transformSync", { skip: noJspi }, async t => {
  const instantiate = WebAssembly.instantiate;
  let start, resume;
  const started = new Promise(resolve => { start = resolve; });
  const gate = new Promise(resolve => { resume = resolve; });
  const spy = t.mock.method(WebAssembly, "instantiate", async (...args) => {
    start("started");
    await gate;
    return instantiate(...args);
  });
  const pending = core.loadWasmPlugins([descriptor("first"), descriptor("second")]);
  try {
    assert.equal(await Promise.race([started, pending.then(() => "finished")]), "started");
    assert.equal(core.transformSync("value;").code, "value;\n");
  } finally {
    resume();
  }
  const plugins = await pending;
  assert.equal(core.transformSync("value;", { plugins }).code, "value;\n");
  assert.equal(spy.mock.callCount(), 1);
});

test("a rejected instantiation does not block the next batch", { skip: noJspi }, async t => {
  t.mock.method(WebAssembly, "instantiate", async () => { throw new Error("guest load failed"); }, { times: 1 });
  const failed = core.loadWasmPlugins([descriptor("failed")]);
  const next = core.loadWasmPlugins([descriptor("next")]);
  await assert.rejects(failed, /guest load failed/);
  assert.equal(core.transformSync("value;", { plugins: await next }).code, "value;\n");
});

test("Wasm batches dispatch by index without a JS visitor", { skip: noJspi }, async () => {
  const backing = Buffer.concat([Buffer.from([0]), diagnostic, Buffer.from([0])]);
  const warn = { ...descriptor("warning", backing.subarray(1, -1)), options: message("Warning", "first") };
  const fail = { ...descriptor("failure", diagnostic.buffer), options: message("Error", "second") };
  for (const api of [core, transformer]) {
    await assert.rejects(api.loadWasmPlugins([warn, descriptor("invalid", new Uint8Array())]));
    const [[first, second], [independent, late]] = await Promise.all([
      api.loadWasmPlugins([warn, fail]),
      api.loadWasmPlugins([descriptor("noop"), { ...fail, stage: "beforeCodegen" }]),
    ]);
    assert.ok(second instanceof api.LoadedWasmPlugin);
    assert.deepEqual([second.type, second.stage, second.semantic, second.name], ["wasm", "afterParse", false, "failure"]);
    assert.throws(() => api.mergePlugins([{ name: "js", visitor: {} }, first]), TypeError);
    const other = api === core ? transformer : core;
    assert.throws(() => other.transformSync("value;", { plugins: [first] }), TypeError);
    assert.equal(api.transformSync("value;", { plugins: [independent] }).code, "value;\n");
    for (let i = 0; i < 2; i++) {
      assert.throws(() => api.transformSync("value;", { plugins: [first, second] }), error => {
        assert.deepEqual(error.diagnostics.map(d => d.message), ["first", "second"]);
        return true;
      });
    }
    // The first listed batch runs last (beforeCodegen); slots must not depend on stage order.
    assert.throws(() => api.transformSync("value;", { plugins: [late, first] }), error => {
      assert.deepEqual(error.diagnostics.map(d => d.message), ["first", "second"]);
      return true;
    });
    const events = [];
    const js = name => ({ name, visitor: { Program() { events.push(name); } } });
    assert.throws(() => api.transformSync("value;", { plugins: [js("before"), second, js("after")] }), SyntaxError);
    assert.deepEqual(events, ["before"]);
    events.length = 0;
    assert.throws(() => api.transformSync("value;", { plugins: [late, js("afterParse")] }), SyntaxError);
    assert.deepEqual(events, ["afterParse"]);
  }
});

test("Wasm plugin indices dispatch to the original list entries", { skip: noJspi }, async () => {
  const plugins = await core.loadWasmPlugins(Array.from({ length: 12 }, (_, index) => ({
    ...descriptor(String(index), diagnostic), options: message("Warning", String(index)),
  })));
  const output = core.transformSync("value;", { plugins: [plugins[10], plugins[2], plugins[11]] });
  assert.deepEqual(output.diagnostics.map(d => d.message), ["10", "2", "11"]);
});

test("transformSync returns Wasm diagnostics from both stages", { skip: noJspi }, async () => {
  const source = '"🌍";';
  const first = { ...message("Warning", "early"), span: { start: 1, end: 5 } };
  const last = { ...message("Hint", "late"), help: "check the string", labels: [{ message: "here", span: first.span }] };
  for (const api of [core, transformer]) {
    const [late, early] = await api.loadWasmPlugins([
      { ...descriptor("late", diagnostic), stage: "beforeCodegen", options: last },
      { ...descriptor("early", diagnostic), options: first },
    ]);
    const visitor = { name: "js", visitor: {} };
    const clean = api.transformSync(source, { plugins: [visitor] });
    assert.ok(!("diagnostics" in clean));
    const output = api.transformSync(source, { sourceMap: true, plugins: [late, visitor, early] });
    assert.equal(output.code, clean.code);
    assert.ok(output.map);
    assert.deepEqual(output.diagnostics, [
      { severity: "warning", message: "early", start: 1, end: 3, labels: [] },
      { severity: "hint", message: "late", start: 0, end: 0, help: "check the string", labels: [{ message: "here", start: 1, end: 3 }] },
    ]);
  }
});

test("a JS visitor can run a nested transform with another Wasm batch", { skip: noJspi }, async () => {
  const load = name => core.loadWasmPlugins([{ ...descriptor(name, diagnostic), options: message("Error", name) }]);
  const [[outer], [inner]] = await Promise.all([load("outer batch"), load("inner batch")]);
  let visits = 0;
  const nested = { name: "nested", visitor: { Program() {
    assert.throws(() => core.transformSync("inner;", { plugins: [inner] }), /inner batch/);
    visits++;
  } } };
  assert.throws(() => core.transformSync("outer;", { plugins: [nested, outer] }), /outer batch/);
  assert.equal(visits, 1);
});

test("the Rust binding requires a callback for a beforeCodegen JS pass", () => {
  const plan = Uint8Array.of(0, 0, 1, 0, 0);
  assert.throws(() => binding.transformSync(Uint8Array.of(120, 59), 2, new Uint8Array(), plan));
});

test("each load uses its host instantiator and options", { skip: noJspi }, async () => {
  const calls = [];
  const load = name => binding.loadWasmPlugins(noop, JSON.stringify([[noop.length, name]]), (bytes, options) => {
    calls.push([name, options]);
    return instantiateWasmPlugin(bytes, options);
  });
  await Promise.all([load("first"), load("second")]);
  assert.deepEqual(calls, [["first", ["first"]], ["second", ["second"]]]);
});

test("the Rust binding executes a Wasm-only plan without a callback and checks both indices", { skip: noJspi }, async () => {
  const handle = await binding.loadWasmPlugins(noop, JSON.stringify([[noop.length, "{}"]]), instantiateWasmPlugin);
  const plan = new Uint8Array(13);
  plan.set([1, 0, 0, 0, 2]); // one afterParse Wasm entry: slot 0, transform 0
  const view = new DataView(plan.buffer);
  const transform = (instances = [handle]) => binding.transformSync(Uint8Array.of(120, 59), 2, new Uint8Array(), plan, undefined, instances);
  assert.doesNotThrow(transform);
  assert.throws(() => transform([{}]));
  const foreign = await transformerBinding.loadWasmPlugins(noop, JSON.stringify([[noop.length, "{}"]]), instantiateWasmPlugin);
  assert.throws(() => transform([foreign]));
  assert.throws(() => transform([]), /plugin instance/);
  view.setUint32(9, 1, true);
  assert.throws(transform, /plugin index/);
  view.setUint32(9, 0, true);
  assert.doesNotThrow(transform);
  view.setUint32(5, 1, true);
  assert.throws(transform, /plugin instance/);
});

// Build the in-tree guests and set their paths to exercise the real guest ABI.
test("React Compiler uses default options through the plugin host", {
  skip: noJspi || !process.env.REACT_COMPILER_WASM,
}, async () => {
  const source = await readFile(process.env.REACT_COMPILER_WASM);
  const plugins = await core.loadWasmPlugins([descriptor("react-compiler", source)]);
  const output = core.transformSync("function View(p) { return <div>{p.x}</div>; }", { filename: "View.jsx", plugins });
  assert.match(output.code, /react\/compiler-runtime/);
});

test("styled-components sees the latest AST and filename across mixed stages", {
  skip: noJspi || !process.env.STYLED_COMPONENTS_WASM,
}, async () => {
  const source = await readFile(process.env.STYLED_COMPONENTS_WASM);
  const [styled] = await core.loadWasmPlugins([{
    ...descriptor("styled-components", source), options: { pure: true, transpileTemplateLiterals: false },
  }]);
  const before = { name: "rename", visitor: { Identifier(node) { if (node.name === "Old") node.name = "Button"; } } };
  const stages = [];
  const observe = stage => ({ name: stage, stage, visitor: { Identifier(node) { if (node.name === "withConfig") stages.push(stage); } } });
  const { code } = core.transformSync("import styled from 'styled-components'; const Old = styled.button<Props>`color: red;`;", {
    filename: "ui/index.tsx", plugins: [observe("beforeCodegen"), before, styled, observe("afterParse")],
  });
  assert.deepEqual(stages, ["afterParse", "beforeCodegen"]);
  assert.match(code, /ui__Button/);
  assert.match(code, /#__PURE__/);
  assert.match(code, /color:red;/);

  const invalid = await core.loadWasmPlugins([{ ...descriptor("styled-components", source), options: { ssr: "no" } }]);
  assert.throws(() => core.transformSync("value;", { plugins: invalid }), /invalid styled-components options/);
});
