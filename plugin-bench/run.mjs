import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { appendFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { arch, cpus, release, totalmem } from "node:os";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";
import { artifacts, nativeSuffix, root } from "./build.mjs";
import { fingerprint, realCorpus, scenarios, upstream } from "./fixtures.mjs";
import { jsPlugins } from "./plugins/index.mjs";

const require = createRequire(import.meta.url);
const script = fileURLToPath(import.meta.url);
const mode = process.argv[2];
const kind = process.argv[3];
const modes = ["baseline", "js", "native", "wasm"];
const probe = () => ({ ns: 0, passes: 0, edits: 0 });
const instrumented = kind === "instrumented";
const pathOf = (name, extension) => join(artifacts, instrumented ? "instrumented" : "plain", name + extension);

if (instrumented) process.env.NAPI_RS_NATIVE_LIBRARY_PATH = pathOf("core", ".node");
const importStart = performance.now();
const { transformSync } = await import("../npm/core/dist/index.js");
const importNs = (performance.now() - importStart) * 1e6;
const take = instrumented ? require(pathOf("core", ".node")).__takeTransformPluginTiming : undefined;

function state(engine, names) {
  const metrics = (instrumented && engine === "js") ? probe() : undefined;
  const options = engine === "js" ? { plugins: jsPlugins(names, metrics) }
    : engine === "native" ? { nativePlugins: names.map(name => pathOf(name, nativeSuffix)) }
    : engine === "wasm" ? { wasmPlugins: names.map(name => [pathOf(name, ".wasm"), ""]) } : {};
  return { metrics, options };
}

function transform(file, pluginOptions, jsx = false) {
  return transformSync(file.source, {
    filename: file.filename, comments: "none", parser: { lang: "jsx", preserveParens: true },
    transformer: { jsx }, ...pluginOptions,
  });
}

function good(output, file) {
  assert.deepEqual(output.diagnostics, [], file.filename);
  return output.code;
}

async function validate(cases) {
  const { expected, normalized } = await import("./oracle.mjs");
  const reports = [];
  for (const { name, names, files } of cases) {
    const states = Object.fromEntries(modes.map(engine => [engine, state(engine, names)]));
    const metrics = { edits: {}, outputSha: {}, exactOutputDifferences: 0, expected: 0, serialExpected: 0, effective: 0, perFile: [] };
    const outputs = Object.fromEntries(modes.slice(1).map(engine => [engine, []]));
    for (const file of files) {
      const oracle = expected(file.source, names);
      const expectedCode = good(transform({ ...file, source: oracle.code }, {}), file);
      const expectedAst = normalized(expectedCode);
      const perFile = { filename: file.filename, js: oracle.mutations, serial: oracle.serialMutations, effective: oracle.effective };
      const codes = [];
      for (const engine of modes.slice(1)) {
        const current = states[engine];
        if (current.metrics) Object.assign(current.metrics, probe());
        take?.();
        const code = good(transform(file, current.options), file);
        codes.push(code);
        outputs[engine].push({ filename: file.filename, source: code });
        if (normalized(code) !== expectedAst) {
          assert.fail(`${name}/${file.filename}/${engine}\nExpected:\n${expectedCode}\nActual:\n${code}`);
        }
        if (instrumented) {
          const count = engine === "js" ? current.metrics.edits : take()[4];
          assert.equal(count, engine === "js" ? oracle.mutations : oracle.serialMutations, `${name}/${file.filename}/${engine} edit count`);
          metrics.edits[engine] = (metrics.edits[engine] ?? 0) + count;
        }
      }
      if (!codes.every(code => code === expectedCode)) metrics.exactOutputDifferences++;
      metrics.expected += oracle.mutations;
      metrics.serialExpected += oracle.serialMutations;
      metrics.effective += oracle.effective;
      metrics.perFile.push(perFile);
    }
    assert.equal(metrics.exactOutputDifferences, 0, `${name} generated code differs from the oracle`);
    for (const [engine, files] of Object.entries(outputs)) metrics.outputSha[engine] = fingerprint(files).sha256;
    reports.push({ name, ...fingerprint(files), ...metrics });
  }

  const file = { filename: "runtime.jsx", source: [
    'import st from "styled-components";',
    'const Box = st.div.attrs({role: "region"})`color: ${import.meta.env.MODE};`;',
    'const view = <Box data-testid={effect()} label={import.meta.env.PUBLIC_LABEL} dev={import.meta.env.DEV}/>;',
    'result(Box, view);',
  ].join("\n") };
  for (const engine of modes.slice(1)) {
    const code = good(transform(file, state(engine, ["styled", "react", "env"]).options, { runtime: "classic", pure: false }), file);
    let captured;
    const styled = { div: { attrs: attrs => ({ withConfig: config => (template, value) => ({ attrs, config, template: [...template], value }) }) } };
    const react = { createElement: (component, props) => ({ component, props }) };
    new Function("st", "React", "effect", "result", code.replace(/^import st from [^\n]+\n/, ""))(
      styled, react, () => assert.fail("removed prop expression executed"), (...values) => { captured = values; },
    );
    assert.deepEqual(captured, [
      { attrs: { role: "region" }, config: { displayName: "Box" }, template: ["color: ", ";"], value: "production" },
      { component: captured[0], props: { label: "café 🧪", dev: false } },
    ], engine);
  }
  return { reports, runtime: "styled chaining, JSX lowering, removed side effect and literal values verified" };
}

function clockSample() {
  let minimum = Infinity;
  const measured = [];
  for (let index = 0; index < 10000; index++) {
    const start = performance.now();
    const elapsed = (performance.now() - start) * 1e6;
    minimum = Math.min(minimum, elapsed);
    measured.push(elapsed);
  }
  measured.sort((left, right) => left - right);
  return { minNs: minimum, p50Ns: measured[5000], p90Ns: measured[9000] };
}

function probeFloor(cases, samples) {
  const files = cases.find(item => item.name === "empty").files.length;
  return Object.fromEntries(["native", "wasm"].map(engine => {
    const values = samples.filter(sample => sample.name === "empty" && sample.engine === engine)
      .map(sample => sample.logicNs / (sample.repeats * files)).sort((left, right) => left - right);
    return [engine, { p50Ns: values[Math.floor(values.length / 2)], p90Ns: values[Math.floor(values.length * 0.9)] }];
  }));
}

function positiveInteger(key, fallback) {
  const value = Number(process.env[key] ?? fallback);
  if (!Number.isSafeInteger(value) || value < 1) throw new Error(`${key} must be a positive integer`);
  return value;
}

function warm(cases, seed) {
  const iterations = positiveInteger("SWC_PLUGIN_ROUNDS", 24);
  const repeats = positiveInteger("SWC_PLUGIN_BATCH", 3);
  const samples = [];
  const stateFor = cases.map(item => modes.map(engine => state(engine, item.names)));
  const expectedStages = (engine, names) => engine === "baseline" ? 0 : engine === "js" ? 1 : names.length;
  for (let round = -8; round < iterations; round++) {
    for (let step = 0; step < cases.length; step++) {
      const scenario = (step + seed + round + 8) % cases.length;
      const { name, files } = cases[scenario];
      for (let slot = 0; slot < modes.length; slot++) {
        const index = (slot + seed + round + 8) % modes.length;
        const engine = modes[index];
        const current = stateFor[scenario][index];
        if (current.metrics) Object.assign(current.metrics, probe());
        take?.();
        let guard = 0;
        const start = performance.now();
        for (let repeat = 0; repeat < repeats; repeat++) {
          for (let offset = 0; offset < files.length; offset++) {
            const file = files[(offset + seed + round + 8) % files.length];
            guard += transform(file, current.options).code.length;
          }
        }
        const totalNs = (performance.now() - start) * 1e6;
        const [stageNs, stagePasses, logicNs, logicPasses, edits] = take?.() ?? [];
        if (instrumented) {
          const passes = expectedStages(engine, cases[scenario].names) * files.length * repeats;
          assert.equal(stagePasses, passes, `${name}/${engine} stage passes`);
          assert.equal(current.metrics?.passes ?? logicPasses, passes, `${name}/${engine} logic passes`);
        }
        if (round < 0) continue;
        samples.push({ phase: "warm", kind, seed, name, engine, round, repeats, totalNs, guard, stageNs, stagePasses,
          logicNs: current.metrics?.ns ?? logicNs, logicPasses: current.metrics?.passes ?? logicPasses, edits: current.metrics?.edits ?? edits });
      }
    }
  }
  return samples;
}

function cold(cases, name, engine, seed) {
  const { names, files } = cases.find(item => item.name === name);
  const current = state(engine, names);
  const first = name === "styled-real" ? "app/components/Header/HeaderLink.js"
    : name === "react" ? "react-boundaries.jsx" : "chain.jsx";
  const fileIndex = files.findIndex(file => file.filename === first);
  const index = fileIndex >= 0 ? fileIndex : 0;
  const start = performance.now();
  let guard = transform(files[index], current.options).code.length;
  const firstNs = (performance.now() - start) * 1e6;
  for (let offset = 1; offset < files.length; offset++) guard += transform(files[(offset + index) % files.length], current.options).code.length;
  return { phase: "cold", kind, name, engine, seed, importNs, firstNs, totalNs: (performance.now() - start) * 1e6, firstFile: files[index].filename, guard };
}

const real = realCorpus();
const cases = scenarios(real);
if (mode === "validate") {
  console.log(JSON.stringify(await validate(cases), null, 2));
} else if (mode === "warm-worker") {
  const clock = clockSample();
  const samples = warm(cases, Number(process.argv[4]));
  console.log(JSON.stringify({ clock, samples, floor: instrumented ? probeFloor(cases, samples) : undefined }));
} else if (mode === "cold-worker") {
  console.log(JSON.stringify(cold(cases, process.argv[4], process.argv[5], Number(process.argv[6]))));
} else if (mode === "bench") {
  const destination = resolve(process.argv[3]);
  const warmProcesses = positiveInteger("SWC_PLUGIN_WARM_PROCESSES", 5);
  const coldProcesses = positiveInteger("SWC_PLUGIN_COLD_PROCESSES", 30);
  const rounds = positiveInteger("SWC_PLUGIN_ROUNDS", 24);
  const batch = positiveInteger("SWC_PLUGIN_BATCH", 3);
  mkdirSync(destination, { recursive: true });
  const raw = join(destination, "samples.jsonl");
  writeFileSync(raw, "");
  const child = (...args) => {
    const start = performance.now();
    const result = spawnSync(process.execPath, [script, ...args], { encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
    const processNs = (performance.now() - start) * 1e6;
    if (result.status !== 0) throw new Error(`${args.join(" ")}\n${result.stderr}\n${result.stdout}`);
    const parsed = JSON.parse(result.stdout);
    return args[0] === "cold-worker" ? { ...parsed, processNs } : parsed;
  };
  for (const kind of ["plain", "instrumented"]) {
    writeFileSync(join(destination, `validation-${kind}.json`), JSON.stringify(child("validate", kind), null, 2));
  }
  const clocks = [];
  const nodeBinding = { darwin: `darwin-${arch()}`, linux: `linux-${arch()}-gnu`, win32: `win32-${arch()}-msvc` }[process.platform];
  const binaries = [process.env.NAPI_RS_NATIVE_LIBRARY_PATH || join(root, "npm/core/dist", `swc-next-core.${nodeBinding}.node`),
    ...["plain", "instrumented"].flatMap(subdir => readdirSync(join(artifacts, subdir)).sort().map(file => join(artifacts, subdir, file)))];
  const textCommand = (command, args) => execFileSync(command, args, { cwd: root, encoding: "utf8" }).trim();
  const metadata = { node: process.version, v8: process.versions.v8, arch: arch(), os: release(), cpus: cpus()[0].model,
    macOS: process.platform === "darwin" ? textCommand("sw_vers", ["-productVersion"]) : null,
    logicalCpuCount: cpus().length, ram: totalmem(), rustc: textCommand("rustc", ["-Vv"]),
    git: textCommand("git", ["rev-parse", "HEAD"]),
    gitDirty: textCommand("git", ["status", "--porcelain"]) !== "",
    binaries: binaries.map(path => ({ path: relative(root, path), sha256: createHash("sha256").update(readFileSync(path)).digest("hex") })),
    nodeOptions: process.env.NODE_OPTIONS ?? null,
    corpus: { head: real.head, upstream }, date: new Date().toISOString(), warmProcesses, coldProcesses,
    rounds, batch, clocks };
  writeFileSync(join(destination, "environment.json"), JSON.stringify(metadata, null, 2));
  const append = samples => appendFileSync(raw, samples.map(sample => JSON.stringify(sample)).join("\n") + "\n");
  for (let seed = 0; seed < warmProcesses; seed++) {
    for (const kind of seed % 2 ? ["instrumented", "plain"] : ["plain", "instrumented"]) {
      const { clock, samples, floor } = child("warm-worker", kind, String(seed));
      append(samples);
      clocks.push({ kind, seed, ...clock, emptyBusinessNsPerFile: floor });
      console.error(`warm ${seed + 1}/${warmProcesses} ${kind}: ${samples.length}`);
    }
  }
  for (let seed = 0; seed < coldProcesses; seed++) {
    for (let offset = 0; offset < cases.length; offset++) {
      const { name } = cases[(offset + seed) % cases.length];
      for (let slot = 0; slot < modes.length; slot++) {
        append([child("cold-worker", "plain", name, modes[(slot + seed) % modes.length], String(seed))]);
      }
    }
    console.error(`cold ${seed + 1}/${coldProcesses}`);
  }
  writeFileSync(join(destination, "environment.json"), JSON.stringify(metadata, null, 2));
} else {
  throw new Error(`Usage: ${script} validate [plain|instrumented] | bench <output-directory>`);
}
