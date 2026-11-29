import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { renderChart, renderResults } from "./charts.mjs";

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
  return { n: sorted.length, p10: quantile(0.1), p50: quantile(0.5), p90: quantile(0.9) };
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
      const native = measurements.native[key].p50;
      return [key, { nativeRatio: result[key].p50 / native, nativeDeltaMs: result[key].p50 - native }];
    }));
  }
  return { name, files, bytes, edits, measurements };
});

const fixed = value => value.toFixed(3);
const cell = (stat, factor = 1) => stat ? `${fixed(stat.p50 * factor)} [${fixed(stat.p10 * factor)}–${fixed(stat.p90 * factor)}]` : "—";
const diff = summary => `${summary.nativeDeltaMs >= 0 ? "+" : ""}${fixed(summary.nativeDeltaMs)} / ${summary.nativeRatio.toFixed(2)}×`;
const label = { baseline: "无插件", js: "JS", native: "Native", wasm: "Wasm" };
const names = { "styled-real": "Styled · 真实", styled: "Styled · 受控", react: "React 去属性", env: "import.meta.env", chain: "三插件链", empty: "空插件" };
const lines = [
  "# SWC Next Transform Plugins：实测", "",
  "## 暖态：业务遍历、插件整段、端到端", "",
  "每格为 `p50 [p10–p90]`，单位 **毫秒/整份语料**。每文件列为 corpus p50 除以文件数，不是逐文件分位数。业务和插件整段使用插桩版；总耗时使用无探针版。", "",
  "| 场景 | 路径 | 文件 / 编辑 | 业务 | 插件整段 | 端到端 | 端到端 μs/文件 | 端到端 Δms / Native |",
  "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |",
];
for (const row of summaries) for (const [engine, result] of Object.entries(row.measurements)) {
  lines.push(`| ${names[row.name]} | ${label[engine]} | ${row.files} / ${row.edits[engine] ?? 0} | ${cell(result.business)} | ${cell(result.stage)} | ${cell(result.total)} | ${fixed(result.total.p50 * 1000 / row.files)} | ${diff(result.comparison.total)} |`);
}
lines.push("", "## 暖态：插件内部阶段相对 Native", "", "每格为 p50 的 `Δms/语料 / ratio`。", "", "| 场景 | JS 业务 | Wasm 业务 | JS 插件整段 | Wasm 插件整段 |", "| --- | ---: | ---: | ---: | ---: |");
for (const { name, measurements: { js, wasm } } of summaries) {
  lines.push(`| ${names[name]} | ${name === "empty" ? "—" : diff(js.comparison.business)} | ${name === "empty" ? "—" : diff(wasm.comparison.business)} | ${diff(js.comparison.stage)} | ${diff(wasm.comparison.stage)} |`);
}
lines.push("", "空插件的 Native 业务计时接近探针下限，不对它计算有解释力的倍数。空对照也不是等量业务比较：JS 仍遍历 ESTree，Native/Wasm 不扫描投影。原始耗时保留在 JSON。");
const instrumented = clocks.filter(clock => clock.kind === "instrumented");
const jsFloor = stats(instrumented.map(clock => clock.p50Ns)).p50;
const nativeFloor = stats(instrumented.map(clock => clock.emptyBusinessNsPerFile.native.p50Ns)).p50;
const wasmFloor = stats(instrumented.map(clock => clock.emptyBusinessNsPerFile.wasm.p50Ns)).p50;
lines.push(`插桩进程的中位探针对照：JS 连续时钟约 ${jsFloor.toFixed(0)} ns；Native/Wasm 空业务约 ${nativeFloor.toFixed(0)} / ${wasmFloor.toFixed(0)} ns/文件（含最小 ABI/视图操作）。均未从其他结果扣除。`);
lines.push("", "## 冷态：首次 transformSync 和首次语料", "", "新 Node 进程；首次调用包含插件查找、加载/编译、实例化和执行。启动、绑定 import、语料读取等不计入调用或语料列，另列 import 与完整子进程。未清理系统页缓存。单位毫秒。", "",
  "| 场景 | 路径 | 首次调用 | 首次整份语料 | 绑定 import | 完整子进程 |", "| --- | --- | ---: | ---: | ---: | ---: |");
for (const row of summaries) for (const [engine, result] of Object.entries(row.measurements)) {
  lines.push(`| ${names[row.name]} | ${label[engine]} | ${cell(result.first)} | ${cell(result.coldCorpus)} | ${cell(result.coldImport)} | ${cell(result.coldProcess)} |`);
}
lines.push("", "计时范围和复现步骤见 `plugin-bench/README.md`。`environment.json` 记录机器、版本和样本参数，`validation-*.json` 记录编辑核对及输出散列，`samples.jsonl` 保留完整原始样本。", "");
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
