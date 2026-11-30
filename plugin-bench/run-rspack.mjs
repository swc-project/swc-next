import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { appendFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join, relative, resolve } from "node:path";
import { arch, cpus, release, totalmem } from "node:os";
import { fileURLToPath } from "node:url";
import { artifacts, nativeSuffix, root } from "./build.mjs";
import { fingerprint } from "./fixtures.mjs";
import { jsPlugins } from "./plugins/index.mjs";
import { createWalker, merge } from "../packages/walker/index.js";
import { decode } from "../packages/protocol/ast/decode.js";
import { encode } from "../packages/protocol/ast/encode.js";
import { encodeSource } from "../packages/protocol/source.js";
import { encodeTransformApiOptions } from "../packages/protocol/transform.js";

const require = createRequire(import.meta.url);
const script = fileURLToPath(import.meta.url);
const mode = process.argv[2];
const threads = Number(process.env.SWC_RSPACK_THREADS || 8);
const modes = ["baseline", "js", "native", "wasm"];
const pathOf = (name, ext) => join(artifacts, "plain", name + ext);

const dashboardRepo = resolve(
  process.env.SWC_LARGE_CORPUS || "/Users/bytedance/Documents/codes/build-tools-performance/cases/react-dashboard",
);

const sim = require(join(artifacts, "rspack-sim.node"));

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

function prepareCorpus(files) {
  const langCode = { js: 0, jsx: 1, ts: 2, tsx: 3 };
  const sources = [];
  const utf16Lens = [];
  const filenames = [];
  const langs = [];
  const encodedConfigs = [];
  const sourceStrings = [];
  const sourceUint8s = [];
  for (const f of files) {
    const buf = Buffer.from(f.source, "utf8");
    sources.push(buf);
    sourceUint8s.push(new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength));
    sourceStrings.push(f.source);
    utf16Lens.push(f.source.length);
    filenames.push(f.filename);
    langs.push(langCode[f.lang]);
    const isTs = f.lang === "ts" || f.lang === "tsx";
    const packed = encodeTransformApiOptions(
      {
        filename: f.filename,
        comments: "none",
        parser: { lang: f.lang, preserveParens: true },
        transformer: { jsx: false, typescript: isTs },
      },
      "plugins",
    );
    encodedConfigs.push(Buffer.from(packed));
  }
  return { files, sources, sourceUint8s, sourceStrings, utf16Lens, filenames, langs, encodedConfigs };
}

function loadScenarios() {
  const raw = collectFiles(join(dashboardRepo, "src"), dashboardRepo);
  const styled = raw.map(injectStyled);
  const react = raw.map(injectReact);
  const env = raw.map(injectEnv);
  const chain = raw.map(f => injectEnv(injectReact(injectStyled(f))));
  return [
    { name: "styled-rspack", label: "Styled-components (Rspack 8T)", edits: 3000, names: ["styled"], corpus: prepareCorpus(styled) },
    { name: "react-rspack", label: "React JSX 去属性 (Rspack 8T)", edits: 6060, names: ["react"], corpus: prepareCorpus(react) },
    { name: "env-rspack", label: "import.meta.env (Rspack 8T)", edits: 6120, names: ["env"], corpus: prepareCorpus(env) },
    { name: "chain-rspack", label: "Three-plugin chain (Rspack 8T)", edits: 15180, names: ["styled", "react", "env"], corpus: prepareCorpus(chain) },
    { name: "chain-raw-rspack", label: "Three-plugin chain 原始零命中 (Rspack 8T)", edits: 0, names: ["styled", "react", "env"], corpus: prepareCorpus(raw) },
    { name: "empty-rspack", label: "Empty plugin (Rspack 8T)", edits: 0, names: ["empty"], corpus: prepareCorpus(raw) },
  ];
}

function joinAstParts([header, spans, kinds, payloads, extra, strings]) {
  const kindsEnd = header.length + spans.length + kinds.length;
  const payloadStart = Math.ceil(kindsEnd / 8) * 8;
  const length = payloadStart + payloads.length + extra.length + strings.length;
  const bytes = new Uint8Array(Math.ceil(length / 4) * 4);
  let offset = 0;
  for (const part of [header, spans, kinds]) {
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

function makeJsCallback(names, corpus) {
  const plugins = jsPlugins(names);
  const walker = createWalker(plugins.length === 1 ? plugins[0].visitor : merge(plugins.map(p => p.visitor)));
  const { sourceStrings, sourceUint8s } = corpus;
  return (fileIdx, _stage, buffer) => {
    const source = sourceStrings[fileIdx];
    const sourceBytes = sourceUint8s[fileIdx];
    const result = decode(buffer, source);
    walker.walk(result.program);
    const parts = encode(result.program, sourceBytes);
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    const langBits = view.getUint32(32, true) & 28;
    const header = new DataView(parts[0].buffer, parts[0].byteOffset, parts[0].byteLength);
    header.setUint32(32, (header.getUint32(32, true) & ~28) | langBits, true);
    return joinAstParts(parts);
  };
}

async function runOnce(scenario, engine) {
  const { corpus, names } = scenario;
  const pluginPaths = engine === "native" ? names.map(n => pathOf(n, nativeSuffix))
    : engine === "wasm" ? names.map(n => pathOf(n, ".wasm")) : [];
  const jsCallback = engine === "js" ? makeJsCallback(names, corpus) : undefined;
  const stages = engine === "js" ? 1 : 0;
  const res = await sim.runRspackParallel(
    corpus.sources,
    corpus.utf16Lens,
    corpus.filenames,
    corpus.langs,
    corpus.encodedConfigs,
    threads,
    engine,
    pluginPaths,
    stages,
    jsCallback,
  );
  assert.equal(res.errorCount, 0, `${scenario.name}/${engine} had ${res.errorCount} errors`);
  return res;
}

async function validate(scenarios) {
  const reports = [];
  for (const sc of scenarios) {
    const results = {};
    for (const engine of modes) {
      results[engine] = await runOnce(sc, engine);
    }
    assert.equal(results.native.checksum, results.js.checksum, `${sc.name}: native checksum !== js checksum`);
    assert.equal(results.wasm.checksum, results.js.checksum, `${sc.name}: wasm checksum !== js checksum`);
    assert.equal(results.native.totalOutputBytes, results.js.totalOutputBytes);
    assert.equal(results.wasm.totalOutputBytes, results.js.totalOutputBytes);
    console.error(`validated ${sc.name} (${threads}T): checksum=${results.native.checksum} bytes=${results.native.totalOutputBytes}`);
    reports.push({
      name: sc.name,
      label: sc.label,
      edits: sc.edits,
      ...fingerprint(sc.corpus.files),
      checksum: results.native.checksum,
    });
  }
  return reports;
}

async function warmWorker(scenarios, seed) {
  const rounds = Number(process.env.SWC_RSPACK_ROUNDS || 6);
  const warmup = Number(process.env.SWC_RSPACK_WARMUP || 2);
  const samples = [];
  for (let round = -warmup; round < rounds; round++) {
    for (let step = 0; step < scenarios.length; step++) {
      const sc = scenarios[(step + seed + round + warmup) % scenarios.length];
      for (let slot = 0; slot < modes.length; slot++) {
        const engine = modes[(slot + seed + round + warmup) % modes.length];
        const res = await runOnce(sc, engine);
        if (round < 0) continue;
        samples.push({ phase: "warm", seed, round, name: sc.name, engine, totalMs: res.totalMs, checksum: res.checksum });
      }
    }
  }
  return samples;
}

async function coldWorker(scenarios, name, engine, seed) {
  const sc = scenarios.find(s => s.name === name);
  const res = await runOnce(sc, engine);
  return { phase: "cold", seed, name, engine, totalMs: res.totalMs, checksum: res.checksum };
}

function stats(values) {
  const sorted = values.toSorted((a, b) => a - b);
  const q = f => {
    const pos = f * (sorted.length - 1);
    const i = Math.floor(pos);
    return sorted[i] + (pos - i) * (sorted[Math.min(i + 1, sorted.length - 1)] - sorted[i]);
  };
  const mean = values.reduce((a, b) => a + b, 0) / values.length;
  return { n: sorted.length, mean, p10: q(0.1), p50: q(0.5), p90: q(0.9) };
}

function renderChart(entry) {
  const engineMeta = {
    baseline: { label: "No plugin", color: "#848D97" },
    js: { label: "JS (1T V8)", color: "#3A86FF" },
    native: { label: "Native (8T)", color: "#2DBD85" },
    wasm: { label: "Wasm (8T)", color: "#AC72E3" },
  };
  const panels = [
    ["warm", `Warm end-to-end (${threads}T Rspack) · ms / corpus`],
    ["cold", `Cold end-to-end (${threads}T Rspack) · ms / corpus`],
  ];
  const cols = panels.map(([key, caption], idx) => {
    const x = idx * 340;
    const rows = Object.entries(engineMeta);
    const max = Math.max(...rows.map(([e]) => entry.measurements[e][key].mean));
    return [
      `  <g transform="translate(${x} 0)">`,
      `    <text class="heading" x="8" y="14">${caption}</text>`,
      ...rows.flatMap(([e, { label, color }], row) => {
        const val = entry.measurements[e][key].mean;
        const cy = 38 + row * 24;
        const w = Math.max(2, Math.round((val / max) * 168));
        return [
          `    <text x="84" y="${cy}" text-anchor="end">${label}</text>`,
          `    <rect x="92" y="${cy - 8}" width="${w}" height="16" rx="4" fill="${color}"/>`,
          `    <text x="${98 + w}" y="${cy}">${val.toFixed(2)}</text>`,
        ];
      }),
      "  </g>",
    ].join("\n");
  });
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="690" height="142" viewBox="-4 -4 690 142">`,
    `  <rect x="-4" y="-4" width="690" height="142" fill="#FFFFFF"/>`,
    `  <style>text { font: 13px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; fill: #555e68; dominant-baseline: central; font-variant-numeric: tabular-nums } .heading { font-weight: 600; fill: #1F2329 }</style>`,
    ...cols,
    "</svg>",
    "",
  ].join("\n");
}

if (mode === "validate") {
  console.log(JSON.stringify(await validate(loadScenarios()), null, 2));
} else if (mode === "warm-worker") {
  console.log(JSON.stringify(await warmWorker(loadScenarios(), Number(process.argv[3]))));
} else if (mode === "cold-worker") {
  console.log(JSON.stringify(await coldWorker(loadScenarios(), process.argv[3], process.argv[4], Number(process.argv[5]))));
} else if (mode === "bench") {
  const dest = resolve(process.argv[3]);
  const warmProcesses = Number(process.env.SWC_RSPACK_WARM_PROCESSES || 3);
  const coldProcesses = Number(process.env.SWC_RSPACK_COLD_PROCESSES || 5);
  const rounds = Number(process.env.SWC_RSPACK_ROUNDS || 6);
  mkdirSync(join(dest, "charts"), { recursive: true });
  const raw = join(dest, "samples.jsonl");
  writeFileSync(raw, "");

  const child = (...args) => {
    const res = spawnSync(process.execPath, [script, ...args], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
    if (res.status !== 0) throw new Error(`${args.join(" ")}\n${res.stderr}\n${res.stdout}`);
    return JSON.parse(res.stdout);
  };

  const reports = child("validate");
  writeFileSync(join(dest, "validation.json"), JSON.stringify(reports, null, 2));
  const samples = [];
  const pushSamples = list => {
    samples.push(...list);
    appendFileSync(raw, list.map(s => JSON.stringify(s)).join("\n") + "\n");
  };

  for (let seed = 0; seed < warmProcesses; seed++) {
    const s = child("warm-worker", String(seed));
    pushSamples(s);
    console.error(`warm ${seed + 1}/${warmProcesses}: ${s.length} samples`);
  }
  for (let seed = 0; seed < coldProcesses; seed++) {
    for (let i = 0; i < reports.length; i++) {
      const { name } = reports[(i + seed) % reports.length];
      for (let j = 0; j < modes.length; j++) {
        pushSamples([child("cold-worker", name, modes[(j + seed) % modes.length], String(seed))]);
      }
    }
    console.error(`cold ${seed + 1}/${coldProcesses}`);
  }

  const summaries = reports.map(rep => {
    const measurements = Object.fromEntries(modes.map(engine => {
      const w = samples.filter(s => s.phase === "warm" && s.name === rep.name && s.engine === engine).map(s => s.totalMs);
      const c = samples.filter(s => s.phase === "cold" && s.name === rep.name && s.engine === engine).map(s => s.totalMs);
      return [engine, { warm: stats(w), cold: stats(c) }];
    }));
    for (const engine of modes) {
      measurements[engine].warmRatio = measurements[engine].warm.mean / measurements.native.warm.mean;
      measurements[engine].coldRatio = measurements[engine].cold.mean / measurements.native.cold.mean;
    }
    return { ...rep, measurements };
  });

  const md = [
    `# SWC Next Rspack-Style Parallel (${threads}T) Plugin Timings`,
    "",
    `Corpus: \`react-dashboard\` (24,148 files / 12.9 MB). Rust worker pool: **${threads} threads** (No plugin / Native / Wasm run 100% in parallel in Rust; JS runs Rust parse/transform/codegen across ${threads} threads and dispatches plugin AST hooks to the single Node.js V8 main thread via N-API \`ThreadsafeFunction\`, matching Rspack's architecture).`,
    "",
    `Samples: ${samples.length} (${warmProcesses} warm processes × ${rounds} rounds + ${coldProcesses} cold processes). Values are \`mean; p50 [p10–p90]\` in **ms / corpus**.`,
    "",
    "| Workload (edits) | Path | Warm end-to-end | Warm vs. Native | Cold end-to-end | Cold vs. Native |",
    "| --- | --- | ---: | ---: | ---: | ---: |",
  ];
  const labels = { baseline: "No plugin", native: "Native", wasm: "Wasm", js: "JS" };
  const fmt = s => `${s.mean.toFixed(2)}; ${s.p50.toFixed(2)} [${s.p10.toFixed(2)}–${s.p90.toFixed(2)}]`;
  for (const s of summaries) {
    for (const e of modes) {
      const m = s.measurements[e];
      md.push(`| ${s.label} (${s.edits}) | ${labels[e]} | ${fmt(m.warm)} | ${m.warmRatio.toFixed(2)}× | ${fmt(m.cold)} | ${m.coldRatio.toFixed(2)}× |`);
    }
    writeFileSync(join(dest, "charts", `${s.name}.svg`), renderChart(s));
  }
  writeFileSync(join(dest, "summary.json"), JSON.stringify(summaries, null, 2));
  writeFileSync(join(dest, "timings.md"), md.join("\n") + "\n");
  const textCommand = (cmd, args, cwd = root) => execFileSync(cmd, args, { cwd, encoding: "utf8" }).trim();
  writeFileSync(join(dest, "environment.json"), JSON.stringify({
    node: process.version, v8: process.versions.v8, arch: arch(), os: release(), cpus: cpus()[0].model,
    macOS: process.platform === "darwin" ? textCommand("sw_vers", ["-productVersion"]) : null,
    logicalCpuCount: cpus().length, ram: totalmem(), rustc: textCommand("rustc", ["-Vv"]),
    threads, warmProcesses, coldProcesses, rounds, date: new Date().toISOString(),
  }, null, 2));
} else {
  throw new Error(`Usage: ${script} validate | bench <output-dir>`);
}
