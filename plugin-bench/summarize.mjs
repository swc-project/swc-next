import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { renderChart, renderResults, workloads } from "./charts.mjs";

const [directory, option] = process.argv.slice(2);
if (!directory || (option && option !== "--readme")) {
  throw new Error("Usage: node plugin-bench/summarize.mjs <results-directory> [--readme]");
}
const read = name => readFileSync(join(directory, name), "utf8");
const samples = read("samples.jsonl").trim().split("\n").map(line => JSON.parse(line));
const validation = JSON.parse(read("validation-instrumented.json"));
const environment = JSON.parse(read("environment.json"));
const { clocks, warmProcesses, rounds, coldProcesses } = environment;
const engines = ["baseline", "js", "native", "wasm"];

function stats(samples) {
  if (samples.length === 0 || samples.some(value => !Number.isFinite(value))) throw new Error("Missing samples");
  const sorted = samples.toSorted((left, right) => left - right);
  const quantile = fraction => {
    const position = fraction * (sorted.length - 1);
    const index = Math.floor(position);
    return sorted[index] + (position - index) * (sorted[Math.min(index + 1, sorted.length - 1)] - sorted[index]);
  };
  const mean = samples.reduce((sum, value) => sum + value, 0) / samples.length;
  return { n: sorted.length, mean, p10: quantile(0.1), p50: quantile(0.5), p90: quantile(0.9) };
}

const summaries = validation.reports.map(({ name, files, bytes, edits }) => {
  const measurements = Object.fromEntries(engines.map(engine => {
    const select = (phase, kind) => samples.filter(sample => sample.name === name && sample.engine === engine && sample.phase === phase && sample.kind === kind);
    const plain = select("warm", "plain");
    const profile = select("warm", "instrumented");
    const cold = select("cold", "plain");
    if (plain.length !== warmProcesses * rounds || profile.length !== plain.length || cold.length !== coldProcesses) {
      throw new Error(`Incomplete sample counts for ${name}/${engine}`);
    }
    const series = (rows, key) => stats(rows.map(row => row[key] / row.repeats / 1e6));
    const byProcess = Object.fromEntries([...new Set(plain.map(row => row.seed))].map(seed => [seed, series(plain.filter(row => row.seed === seed), "totalNs")]));
    return [engine, {
      total: series(plain, "totalNs"), profileTotal: series(profile, "totalNs"),
      stage: engine === "baseline" ? null : series(profile, "stageNs"),
      business: engine === "baseline" ? null : series(profile, "logicNs"),
      first: stats(cold.map(row => row.firstNs / 1e6)), coldCorpus: stats(cold.map(row => row.totalNs / 1e6)),
      coldImport: stats(cold.map(row => row.importNs / 1e6)), coldProcess: stats(cold.map(row => row.processNs / 1e6)), byProcess,
    }];
  }));
  for (const [engine, result] of Object.entries(measurements)) {
    result.comparison = Object.fromEntries(["total", "stage", "business", "first", "coldCorpus"].filter(key => result[key]).map(key => {
      const native = measurements.native[key].mean;
      return [key, { nativeRatio: result[key].mean / native, nativeDeltaMs: result[key].mean - native }];
    }));
  }
  return { name, files, bytes, edits, measurements };
});

const fixed = value => value.toFixed(3);
const cell = stat => stat ? `${fixed(stat.mean)}; ${fixed(stat.p50)} [${fixed(stat.p10)}–${fixed(stat.p90)}]` : "—";
const diff = summary => `${summary.nativeDeltaMs >= 0 ? "+" : ""}${fixed(summary.nativeDeltaMs)} / ${summary.nativeRatio.toFixed(2)}×`;
const label = { baseline: "No plugin", js: "JS", native: "Native", wasm: "Wasm" };
const lines = [
  "# SWC Next Transform Plugin Timings", "",
  "## Warm: Plugin Logic, Full Plugin Routine, and End-to-End", "",
  "Timing cells show `mean; p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus mean by the number of files. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.", "",
  "Warm plugin measures walking and editing ESTree in JS, traversing and mutating the host `Ast` in place in Native, or traversing and editing the full `ffi2` AST in Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and host AST validation/application where applicable. Native/Wasm reuse thread-local caches (and Wasm reuses a thread-local Wasmtime `Store` + `Instance` with direct `ffi2` writes into guest linear memory). Warm timings exclude the first Native library load, Wasm compilation, and initial instance setup.", "",
  "| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |",
  "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |",
];
for (const row of summaries) for (const [engine, result] of Object.entries(row.measurements)) {
  lines.push(`| ${workloads[row.name]} | ${label[engine]} | ${row.files} / ${row.edits[engine] ?? 0} | ${cell(result.business)} | ${cell(result.stage)} | ${cell(result.total)} | ${fixed(result.total.mean * 1000 / row.files)} | ${diff(result.comparison.total)} |`);
}
lines.push("", "## Warm: Plugin Timings vs. Native", "", "Each cell compares arithmetic means with Native as `Δms per corpus / ratio`.", "", "| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |", "| --- | ---: | ---: | ---: | ---: |");
for (const { name, measurements: { js, wasm } } of summaries) {
  lines.push(`| ${workloads[name]} | ${name.startsWith("empty") ? "—" : diff(js.comparison.business)} | ${name.startsWith("empty") ? "—" : diff(wasm.comparison.business)} | ${diff(js.comparison.stage)} | ${diff(wasm.comparison.stage)} |`);
}
lines.push("", "The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.");
const instrumented = clocks.filter(clock => clock.kind === "instrumented");
const jsFloor = stats(instrumented.map(clock => clock.p50Ns)).p50;
const nativeFloor = stats(instrumented.map(clock => clock.emptyBusinessNsPerFile.native.p50Ns)).p50;
const wasmFloor = stats(instrumented.map(clock => clock.emptyBusinessNsPerFile.wasm.p50Ns)).p50;
lines.push(`Median measurement floor in instrumented processes: about ${jsFloor.toFixed(0)} ns between consecutive JS clock reads; about ${nativeFloor.toFixed(0)} / ${wasmFloor.toFixed(0)} ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.`);
lines.push("", "## Cold Timings", "", "Cold end-to-end measures the first full corpus pass in a fresh Node process, including plugin lookup, loading or compilation, instantiation, and execution where applicable. The first `transformSync` call is also reported separately. Both exclude process startup, binding import, and corpus loading. The system page cache is not cleared. Timing cells show `mean; p50 [p10–p90]` in milliseconds.", "",
  "| Workload | Path | Cold end-to-end (corpus) | First call | Binding import | Total child-process time |", "| --- | --- | ---: | ---: | ---: | ---: |");
for (const row of summaries) for (const [engine, result] of Object.entries(row.measurements)) {
  lines.push(`| ${workloads[row.name]} | ${label[engine]} | ${cell(result.coldCorpus)} | ${cell(result.first)} | ${cell(result.coldImport)} | ${cell(result.coldProcess)} |`);
}
lines.push("", "See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.", "");
writeFileSync(join(directory, "summary.json"), JSON.stringify(summaries, null, 2));
writeFileSync(join(directory, "timings.md"), lines.join("\n"));
mkdirSync(join(directory, "charts"), { recursive: true });
for (const summary of summaries) {
  writeFileSync(join(directory, "charts", `${summary.name}.svg`), renderChart(summary));
}
if (option === "--readme") {
  const path = new URL("./README.md", import.meta.url);
  const header = "<!-- benchmark-results:start -->";
  const footer = "<!-- benchmark-results:end -->";
  const readme = readFileSync(path, "utf8");
  const start = readme.indexOf(header);
  const end = readme.indexOf(footer);
  if (start === -1 || end < start) throw new Error("Missing README result markers");
  const results = renderResults(summaries, environment, samples.length);
  writeFileSync(path, `${readme.slice(0, start + header.length)}\n\n${results}\n\n${readme.slice(end)}`);
}
