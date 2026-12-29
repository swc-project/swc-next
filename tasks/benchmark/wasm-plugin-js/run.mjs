import assert from "node:assert/strict";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { instantiateWasmPlugin } from "../../../packages/protocol/js-plugins/instantiate.js";

const [pluginPath, plugin = "ident-rename"] = process.argv.slice(2);
assert(pluginPath, "Usage: node run.mjs <plugin.wasm> [plugin]");
const defaults = new Map([
  ["ident-rename", "hello.js,backbone-1.1.0.js,three-0.138.3.js"],
  ["react-remove-properties", "cal.com.tsx"],
  ["react-compiler", "RadixUIAdoptionSection.jsx"],
]);
assert(defaults.has(plugin), `Unknown plugin benchmark: ${plugin}`);

const bindingPath = resolve(
  process.env.WASM_PLUGIN_JS_BINDING ??
    join(
      import.meta.dirname,
      "../../../target/benchmark-wasm-plugin-js/benchmark-wasm-plugin-js.node.mjs",
    ),
);
const { benchmark } = await import(pathToFileURL(bindingPath).href);

function loadFixtures() {
  const selected = process.env.JS_PLUGIN_FILES;
  const names = selected === undefined ? defaults.get(plugin).split(",") : selected.split(",");
  const paths = new Map();
  for (const directory of ["../files", "../js-plugin/fixtures"]) {
    const root = join(import.meta.dirname, directory);
    for (const entry of readdirSync(root, { withFileTypes: true })) {
      if (entry.isFile() && /\.(?:js|jsx|ts|tsx)$/.test(entry.name)) {
        paths.set(entry.name, join(root, entry.name));
      }
    }
  }
  const ordered = [];
  for (const raw of names) {
    const name = raw.trim();
    if (!name) continue;
    assert(paths.has(name), `Unknown benchmark fixture: ${name}`);
    ordered.push({ name, source: readFileSync(paths.get(name), "utf8") });
  }
  ordered.sort((left, right) => (left.name < right.name ? -1 : left.name > right.name ? 1 : 0));
  assert(ordered.length > 0, "Select at least one benchmark fixture");
  return ordered;
}

function iterations(name, fallback) {
  const value = process.env[name];
  if (value === undefined) return fallback;
  const parsed = Number(value);
  assert(Number.isInteger(parsed) && parsed > 0, `${name} must be a positive integer`);
  return parsed;
}

function medianMs(samples, key) {
  const sorted = samples.map(sample => Number(sample[key])).sort((a, b) => a - b);
  const lower = sorted[Math.floor((sorted.length - 1) / 2)];
  const upper = sorted[Math.floor(sorted.length / 2)];
  return ((lower + upper) / 2e6).toFixed(3);
}

const fixtures = loadFixtures();
const result = JSON.parse(
  await benchmark(
    new Uint8Array(readFileSync(pluginPath)),
    JSON.stringify(fixtures),
    iterations("JS_PLUGIN_WARMUP", 3),
    iterations("JS_PLUGIN_SAMPLES", 20),
    instantiateWasmPlugin,
  ),
);
if (process.env.JS_PLUGIN_REPORT_DIR) {
  writeFileSync(join(process.env.JS_PLUGIN_REPORT_DIR, "wasm.json"), JSON.stringify(result));
}
const report = result.wasm;
const files = fixtures.map(file => file.name).join(",");
console.log(
  `js-runtime/${plugin} (${files}, median of ${report.samples.length}): ` +
    `parse ${medianMs(report.samples, "parseNs")} ms, ` +
    `plugin ${medianMs(report.samples, "pluginNs")} ms, ` +
    `print ${medianMs(report.samples, "printNs")} ms, ` +
    `total ${medianMs(report.samples, "elapsedNs")} ms ` +
    `[cold plugin ${(Number(report.coldPluginNs) / 1e6).toFixed(3)} ms]`,
);
console.log(
  `JS runtime plugin load ${(result.loadNs / 1e6).toFixed(3)} ms, ` +
    `raw output hash ${report.rawOutputHash}`,
);
