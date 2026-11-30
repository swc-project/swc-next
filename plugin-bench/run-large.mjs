import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { appendFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join, relative, resolve } from "node:path";
import { arch, cpus, release, totalmem } from "node:os";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";
import { artifacts, nativeSuffix, root } from "./build.mjs";
import { fingerprint } from "./fixtures.mjs";
import { jsPlugins } from "./plugins/index.mjs";

const require = createRequire(import.meta.url);
const script = fileURLToPath(import.meta.url);
const mode = process.argv[2];
const kind = process.argv[3];
const modes = ["baseline", "js", "native", "wasm"];
const probe = () => ({ ns: 0, passes: 0, edits: 0 });
const instrumented = kind === "instrumented";
const pathOf = (name, extension) => join(artifacts, instrumented ? "instrumented" : "plain", name + extension);

const dashboardRepo = resolve(
  process.env.SWC_LARGE_CORPUS || "/Users/bytedance/Documents/codes/build-tools-performance/cases/react-dashboard",
);

if (instrumented) process.env.NAPI_RS_NATIVE_LIBRARY_PATH = pathOf("core", ".node");
const importStart = performance.now();
const { transformSync } = await import("../npm/core/dist/index.js");
const importNs = (performance.now() - importStart) * 1e6;
const take = instrumented ? require(pathOf("core", ".node")).__takeTransformPluginTiming : undefined;

function collectFiles(dir, baseDir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      collectFiles(full, baseDir, out);
    } else if (entry.isFile() && /\.(?:ts|tsx|js|jsx)$/.test(entry.name) && !entry.name.endsWith(".d.ts")) {
      const lang = entry.name.endsWith(".tsx") ? "tsx"
        : entry.name.endsWith(".jsx") ? "jsx"
        : entry.name.endsWith(".ts") ? "ts" : "js";
      out.push({ filename: relative(baseDir, full), lang, source: readFileSync(full, "utf8") });
    }
  }
  return out;
}

function injectStyled(file) {
  const name = basename(file.filename);
  if (name !== "Panel.tsx" && name !== "PanelHeader.tsx") return file;
  const tag = name === "Panel.tsx" ? "PanelShell" : "HeaderShell";
  return {
    ...file,
    source: `import styled from "styled-components";\nconst ${tag} = styled.div\`display: block;\`;\n${file.source}`,
  };
}

function injectReact(file) {
  if (file.lang !== "tsx" && file.lang !== "jsx") return file;
  const id = file.filename.replace(/[^a-zA-Z0-9_-]/g, "-");
  // Add data-testid to the first JSX opening tag in return statement
  const updated = file.source.replace(
    /return\s*<([A-Za-z][A-Za-z0-9._-]*)(\s|>)/,
    `return <$1 data-testid="${id}"$2`,
  );
  return updated === file.source ? file : { ...file, source: updated };
}

function injectEnv(file) {
  const name = basename(file.filename);
  if (name !== "config.ts" && name !== "policy.ts" && name !== "labels.ts") return file;
  return {
    ...file,
    source: `${file.source}\nexport const __runtimeEnv = import.meta.env.MODE === "production" && !import.meta.env.DEV;\n`,
  };
}

function loadLargeScenarios() {
  const rawFiles = collectFiles(join(dashboardRepo, "src"), dashboardRepo);
  const styledFiles = rawFiles.map(injectStyled);
  const reactFiles = rawFiles.map(injectReact);
  const envFiles = rawFiles.map(injectEnv);
  const chainFiles = rawFiles.map(f => injectEnv(injectReact(injectStyled(f))));
  return [
    { name: "styled-dashboard", names: ["styled"], files: styledFiles },
    { name: "react-dashboard", names: ["react"], files: reactFiles },
    { name: "env-dashboard", names: ["env"], files: envFiles },
    { name: "chain-dashboard", names: ["styled", "react", "env"], files: chainFiles },
    { name: "chain-raw-dashboard", names: ["styled", "react", "env"], files: rawFiles },
    { name: "empty-dashboard", names: ["empty"], files: rawFiles },
  ];
}

function state(engine, names) {
  const metrics = (instrumented && engine === "js") ? probe() : undefined;
  const options = engine === "js" ? { plugins: jsPlugins(names, metrics) }
    : engine === "native" ? { nativePlugins: names.map(name => pathOf(name, nativeSuffix)) }
    : engine === "wasm" ? { wasmPlugins: names.map(name => [pathOf(name, ".wasm"), ""]) } : {};
  return { metrics, options };
}

function transform(file, pluginOptions) {
  return transformSync(file.source, {
    filename: file.filename,
    comments: "none",
    parser: { lang: file.lang, preserveParens: true },
    transformer: { jsx: false, typescript: file.lang === "ts" || file.lang === "tsx" },
    ...pluginOptions,
  });
}

function good(output, file) {
  assert.deepEqual(output.diagnostics, [], file.filename);
  return output.code;
}

function validate(cases) {
  const reports = [];
  for (const { name, names, files } of cases) {
    const states = Object.fromEntries(modes.map(engine => [engine, state(engine, names)]));
    const edits = {};
    const outputSha = {};
    const hashes = Object.fromEntries(modes.slice(1).map(engine => [engine, createHash("sha256")]));
    let diffFiles = 0;
    for (const file of files) {
      let refCode = null;
      for (const engine of modes.slice(1)) {
        const current = states[engine];
        if (current.metrics) Object.assign(current.metrics, probe());
        take?.();
        const code = good(transform(file, current.options), file);
        hashes[engine].update(`${file.filename}\0${code}\0`);
        if (refCode === null) refCode = code;
        else if (code !== refCode) {
          diffFiles++;
          assert.fail(`${name}/${file.filename}/${engine} output differs from js`);
        }
        if (instrumented) {
          const count = engine === "js" ? current.metrics.edits : take()[4];
          edits[engine] = (edits[engine] ?? 0) + count;
        }
      }
    }
    if (instrumented) {
      assert.equal(edits.native, edits.js, `${name} native vs js edits`);
      assert.equal(edits.wasm, edits.js, `${name} wasm vs js edits`);
    }
    for (const engine of modes.slice(1)) outputSha[engine] = hashes[engine].digest("hex");
    reports.push({ name, ...fingerprint(files), edits, outputSha, diffFiles });
    console.error(`validated ${name}: files=${files.length} edits=${JSON.stringify(edits)}`);
  }
  return { reports };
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
  const files = cases.find(item => item.name === "empty-dashboard").files.length;
  return Object.fromEntries(["native", "wasm"].map(engine => {
    const values = samples.filter(sample => sample.name === "empty-dashboard" && sample.engine === engine)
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
  const iterations = positiveInteger("SWC_LARGE_ROUNDS", 4);
  const warmupRounds = positiveInteger("SWC_LARGE_WARMUP", 1);
  const repeats = positiveInteger("SWC_LARGE_BATCH", 1);
  const samples = [];
  const stateFor = cases.map(item => modes.map(engine => state(engine, item.names)));
  const expectedStages = (engine, names) => engine === "baseline" ? 0 : engine === "js" ? 1 : names.length;
  for (let round = -warmupRounds; round < iterations; round++) {
    for (let step = 0; step < cases.length; step++) {
      const scenario = (step + seed + round + warmupRounds) % cases.length;
      const { name, files } = cases[scenario];
      for (let slot = 0; slot < modes.length; slot++) {
        const index = (slot + seed + round + warmupRounds) % modes.length;
        const engine = modes[index];
        const current = stateFor[scenario][index];
        if (current.metrics) Object.assign(current.metrics, probe());
        take?.();
        let guard = 0;
        const start = performance.now();
        for (let repeat = 0; repeat < repeats; repeat++) {
          for (let offset = 0; offset < files.length; offset++) {
            const file = files[(offset + seed + round + warmupRounds) % files.length];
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
        samples.push({
          phase: "warm", kind, seed, name, engine, round, repeats, totalNs, guard, stageNs, stagePasses,
          logicNs: current.metrics?.ns ?? logicNs, logicPasses: current.metrics?.passes ?? logicPasses,
          edits: current.metrics?.edits ?? edits,
        });
      }
    }
  }
  return samples;
}

function cold(cases, name, engine, seed) {
  const { names, files } = cases.find(item => item.name === name);
  const current = state(engine, names);
  const start = performance.now();
  let guard = transform(files[0], current.options).code.length;
  const firstNs = (performance.now() - start) * 1e6;
  for (let offset = 1; offset < files.length; offset++) {
    guard += transform(files[offset], current.options).code.length;
  }
  return {
    phase: "cold", kind, name, engine, seed, importNs, firstNs,
    totalNs: (performance.now() - start) * 1e6, firstFile: files[0].filename, guard,
  };
}

const cases = loadLargeScenarios();
if (mode === "validate") {
  console.log(JSON.stringify(validate(cases), null, 2));
} else if (mode === "warm-worker") {
  const clock = clockSample();
  const samples = warm(cases, Number(process.argv[4]));
  console.log(JSON.stringify({ clock, samples, floor: instrumented ? probeFloor(cases, samples) : undefined }));
} else if (mode === "cold-worker") {
  console.log(JSON.stringify(cold(cases, process.argv[4], process.argv[5], Number(process.argv[6]))));
} else if (mode === "bench") {
  const destination = resolve(process.argv[3]);
  const warmProcesses = positiveInteger("SWC_LARGE_WARM_PROCESSES", 2);
  const coldProcesses = positiveInteger("SWC_LARGE_COLD_PROCESSES", 5);
  const rounds = positiveInteger("SWC_LARGE_ROUNDS", 4);
  const batch = positiveInteger("SWC_LARGE_BATCH", 1);
  mkdirSync(destination, { recursive: true });
  const raw = join(destination, "samples.jsonl");
  writeFileSync(raw, "");
  const child = (...args) => {
    const start = performance.now();
    const result = spawnSync(process.execPath, [script, ...args], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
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
  const binaries = [
    process.env.NAPI_RS_NATIVE_LIBRARY_PATH || join(root, "npm/core/dist", `swc-next-core.${nodeBinding}.node`),
    ...["plain", "instrumented"].flatMap(subdir => readdirSync(join(artifacts, subdir)).sort().map(file => join(artifacts, subdir, file))),
  ];
  const textCommand = (command, args, cwd = root) => execFileSync(command, args, { cwd, encoding: "utf8" }).trim();
  const metadata = {
    node: process.version, v8: process.versions.v8, arch: arch(), os: release(), cpus: cpus()[0].model,
    macOS: process.platform === "darwin" ? textCommand("sw_vers", ["-productVersion"]) : null,
    logicalCpuCount: cpus().length, ram: totalmem(), rustc: textCommand("rustc", ["-Vv"]),
    git: textCommand("git", ["rev-parse", "HEAD"]),
    gitDirty: textCommand("git", ["status", "--porcelain"]) !== "",
    binaries: binaries.map(path => ({ path: relative(root, path), sha256: createHash("sha256").update(readFileSync(path)).digest("hex") })),
    nodeOptions: process.env.NODE_OPTIONS ?? null,
    corpus: {
      name: "build-tools-performance/cases/react-dashboard",
      head: textCommand("git", ["rev-parse", "HEAD"], dashboardRepo),
      upstream: "https://github.com/rstackjs/build-tools-performance",
    },
    date: new Date().toISOString(), warmProcesses, coldProcesses, rounds, batch, clocks,
  };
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
