import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

const [host, guest, plugin = "ident-rename"] = process.argv.slice(2);
assert(host && guest, "Usage: node compare.mjs <Rust benchmark binary> <plugin.wasm> [plugin]");
const defaults = new Map([
  ["ident-rename", "hello.js,backbone-1.1.0.js,three-0.138.3.js"],
  ["react-remove-properties", "cal.com.tsx"],
]);
assert(defaults.has(plugin), `Unknown plugin benchmark: ${plugin}`);
const run = promisify(execFile);
const reports = mkdtempSync(join(tmpdir(), "swc-plugin-benchmark-"));
const selected = process.env.JS_PLUGIN_FILES;
const env = {
  ...process.env,
  JS_PLUGIN_FILES: selected ?? defaults.get(plugin),
  JS_PLUGIN_REPORT_DIR: reports,
};

function medianMs(samples, key) {
  const sorted = samples.map(sample => Number(sample[key])).sort((a, b) => a - b);
  const lower = sorted[Math.floor((sorted.length - 1) / 2)];
  const upper = sorted[Math.floor(sorted.length / 2)];
  return ((lower + upper) / 2e6).toFixed(3);
}

function print(mode, report) {
  console.log(
    `${mode}/${plugin} (${env.JS_PLUGIN_FILES}, median of ${report.samples.length}): ` +
    `parse ${medianMs(report.samples, "parseNs")} ms, ` +
    `plugin ${medianMs(report.samples, "pluginNs")} ms, ` +
    `print ${medianMs(report.samples, "printNs")} ms, ` +
    `total ${medianMs(report.samples, "elapsedNs")} ms ` +
    `[cold plugin ${(Number(report.coldPluginNs) / 1e6).toFixed(3)} ms]`,
  );
}

try {
  const native = JSON.parse((await run(host, [plugin], { env })).stdout);
  const wasmBench = join(import.meta.dirname, "../wasm-plugin-js/run.mjs");
  await run(process.execPath, [...process.execArgv, wasmBench, guest, plugin], { env });
  const { wasm, loadNs } = JSON.parse(readFileSync(join(reports, "wasm.json"), "utf8"));
  assert.equal(wasm.rawOutputHash, native.rawOutputHash, "Wasm and native output differ");
  const bench = join(import.meta.dirname, "../js-plugin/bench.mjs");
  for (const mode of ["ffi1", "ffi2"]) {
    await run(process.execPath, [...process.execArgv, bench, plugin, mode], { env });
    const js = JSON.parse(readFileSync(join(reports, `${mode}-${plugin}.json`), "utf8"));
    if (selected === undefined) {
      assert(js.outcomes.some(file => file.changed), `${mode}/${plugin} did not change the default fixtures`);
    }
    print(mode, js);
    if (js.rawOutputHash !== native.rawOutputHash) {
      const message = `${mode} printed different bytes for this corpus`;
      if (selected === undefined) throw new Error(message);
      console.error(message);
    }
  }
  print("wasm", wasm);
  print("native", native);
  console.log(`JS WebAssembly plugin load ${(loadNs / 1e6).toFixed(3)} ms`);
} finally {
  rmSync(reports, { recursive: true, force: true });
}
