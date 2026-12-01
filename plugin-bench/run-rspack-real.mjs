import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { arch, cpus, release, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

import { createWalker, merge } from "../packages/walker/index.js";
import { decode } from "../packages/protocol/ast/decode.js";
import { encode } from "../packages/protocol/ast/encode.js";
import { encodeSource } from "../packages/protocol/source.js";
import { artifacts, nativeSuffix, root } from "./build.mjs";
import { jsPlugins } from "./plugins/index.mjs";

const script = fileURLToPath(import.meta.url);
const rspackWorktree = resolve(
  process.env.RSPACK_WORKTREE || "/Users/bytedance/Documents/codes/rspack/target/worktree-swc-next-loader",
);
const rspackCorePath = join(rspackWorktree, "packages/rspack/dist/index.js");
const appDir = resolve(process.env.SWC_RSPACK_APP || join(artifacts, "rspack-app"));
const nativeDir = resolve(process.env.SWC_RSPACK_NATIVE_DIR || join(artifacts, "rspack-native"));
const wasmDir = resolve(process.env.SWC_RSPACK_WASM_DIR || join(artifacts, "plain"));

const NUM_FEATURES = Number(process.env.SWC_RSPACK_FEATURES || 100);
const COMPONENTS_PER_FEATURE = Number(process.env.SWC_RSPACK_COMPONENTS_PER_FEATURE || 50);
// Default: 100 features × 50 components + 100 barrels + 1 entry = 5,101 modules (~4.5 MB TS/TSX)
const MODES = ["baseline", "native", "wasm", "js"];

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

async function runSingleSwcLoaderBuild(rspack, raw, outDir) {
  const entry = raw ? "./src/index-raw.tsx" : "./src/index.tsx";
  const config = {
    context: appDir,
    mode: "development",
    entry,
    devtool: false,
    cache: false,
    output: { path: outDir, filename: "main.js", clean: false },
    resolve: { extensions: [".tsx", ".ts", ".jsx", ".js"] },
    optimization: { minimize: false },
    module: {
      rules: [
        {
          test: /\.[jt]sx?$/,
          exclude: /node_modules/,
          loader: "builtin:swc-loader",
          options: {
            jsc: {
              parser: { syntax: "typescript", tsx: true },
              transform: { react: { runtime: "automatic", development: false } },
            },
          },
        },
      ],
    },
  };
  const t0 = performance.now();
  const compiler = rspack(config);
  const stats = await new Promise((resolvePromise, rejectPromise) => {
    compiler.run((err, st) => (err ? rejectPromise(err) : resolvePromise(st)));
  });
  const elapsedMs = performance.now() - t0;
  await new Promise((resolvePromise, rejectPromise) => {
    compiler.close((err) => (err ? rejectPromise(err) : resolvePromise()));
  });
  if (stats.hasErrors()) {
    throw new Error("builtin:swc-loader build failed");
  }
  return { elapsedMs };
}

const SCENARIOS = [
  { name: "styled-rspack", label: "Styled-components (Rspack)", plugins: ["styled"], raw: false },
  { name: "react-rspack", label: "React JSX 去属性 (Rspack)", plugins: ["react"], raw: false },
  { name: "env-rspack", label: "import.meta.env (Rspack)", plugins: ["env"], raw: false },
  { name: "chain-rspack", label: "Three-plugin chain (Rspack)", plugins: ["styled", "react", "env"], raw: false },
  { name: "chain-raw-rspack", label: "Three-plugin chain 原始零命中 (Rspack)", plugins: ["styled", "react", "env"], raw: true },
  { name: "empty-rspack", label: "Empty plugin (Rspack)", plugins: ["empty"], raw: false },
];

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

function makeJsPluginCallback(pluginNames) {
  const visitors = jsPlugins(pluginNames).map((p) => p.visitor);
  const walker = createWalker(visitors.length === 1 ? visitors[0] : merge(visitors));
  return (_filename, source, _stage, buffer) => {
    const sourceBytes = encodeSource(source);
    const decoded = decode(buffer, source);
    walker.walk(decoded.program);
    const parts = encode(decoded.program, sourceBytes);
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    const langBits = view.getUint32(32, true) & 28;
    const header = new DataView(parts[0].buffer, parts[0].byteOffset, parts[0].byteLength);
    header.setUint32(32, (header.getUint32(32, true) & ~28) | langBits, true);
    return joinAstParts(parts);
  };
}

function ensureAppGenerated() {
  const markerPath = join(appDir, ".meta.json");
  const expectedMeta = {
    features: NUM_FEATURES,
    componentsPerFeature: COMPONENTS_PER_FEATURE,
    version: 1,
  };
  if (existsSync(markerPath)) {
    try {
      const current = JSON.parse(readFileSync(markerPath, "utf8"));
      if (
        current.features === expectedMeta.features &&
        current.componentsPerFeature === expectedMeta.componentsPerFeature &&
        current.version === expectedMeta.version
      ) {
        return current;
      }
    } catch {}
  }

  rmSync(appDir, { recursive: true, force: true });
  mkdirSync(join(appDir, "src/features"), { recursive: true });
  mkdirSync(join(appDir, "src/raw-features"), { recursive: true });
  mkdirSync(join(appDir, "node_modules/react"), { recursive: true });
  mkdirSync(join(appDir, "node_modules/styled-components"), { recursive: true });

  writeFileSync(
    join(appDir, "package.json"),
    JSON.stringify({ name: "rspack-swc-next-bench-app", private: true, type: "module" }, null, 2),
  );
  writeFileSync(
    join(appDir, "node_modules/react/package.json"),
    JSON.stringify({ name: "react", version: "19.0.0", main: "index.js", exports: { ".": "./index.js", "./jsx-runtime": "./jsx-runtime.js" } }),
  );
  writeFileSync(
    join(appDir, "node_modules/react/index.js"),
    "export const Fragment = Symbol.for('react.fragment');\nexport function createElement(type, props, ...children) { return { type, props, children }; }\n",
  );
  writeFileSync(
    join(appDir, "node_modules/react/jsx-runtime.js"),
    "export const Fragment = Symbol.for('react.fragment');\nexport function jsx(type, props, key) { return { type, props, key }; }\nexport const jsxs = jsx;\n",
  );
  writeFileSync(
    join(appDir, "node_modules/styled-components/package.json"),
    JSON.stringify({ name: "styled-components", version: "6.0.0", main: "index.js" }),
  );
  writeFileSync(
    join(appDir, "node_modules/styled-components/index.js"),
    `function makeTag(base, cfg) {
  const fn = (strings, ...exprs) => ({ __styled: true, base, cfg, strings, exprs });
  fn.withConfig = (nextCfg) => makeTag(base, { ...cfg, ...nextCfg });
  return fn;
}
const styled = (comp) => makeTag(comp, {});
styled.div = makeTag("div", {});
styled.section = makeTag("section", {});
styled.span = makeTag("span", {});
export default styled;
`,
  );

  let totalBytes = 0;
  let totalFiles = 0;
  let styledEdits = 0;
  let reactEdits = 0;
  let envEdits = 0;

  const entryImports = [];
  const entryUses = [];
  const rawEntryImports = [];
  const rawEntryUses = [];

  for (let f = 0; f < NUM_FEATURES; f++) {
    const featName = `feature_${String(f).padStart(3, "0")}`;
    const featDir = join(appDir, "src/features", featName);
    const rawFeatDir = join(appDir, "src/raw-features", featName);
    mkdirSync(featDir, { recursive: true });
    mkdirSync(rawFeatDir, { recursive: true });

    const barrelImports = [];
    const barrelUses = [];
    const rawBarrelImports = [];
    const rawBarrelUses = [];

    for (let c = 0; c < COMPONENTS_PER_FEATURE; c++) {
      const idx = f * COMPONENTS_PER_FEATURE + c;
      const compName = `Widget_${f}_${c}`;
      const hasStyled = idx % 8 === 0;
      const hasReact = idx % 4 === 1;
      const hasEnv = idx % 4 === 2;

      const lines = [];
      if (hasStyled) {
        lines.push('import styled from "styled-components";');
      }
      lines.push(`export interface ${compName}Props {`);
      lines.push("  title: string;");
      lines.push("  count: number;");
      lines.push("  active?: boolean;");
      lines.push("}");

      if (hasStyled) {
        lines.push(`const ${compName}Card = styled.div\``);
        lines.push("  display: flex;");
        lines.push("  padding: 12px;");
        lines.push("`;");
        lines.push(`const ${compName}Badge = styled.span\``);
        lines.push("  font-weight: 600;");
        lines.push("`;");
        styledEdits += 2;
      }

      lines.push(`export function ${compName}(props: ${compName}Props) {`);
      lines.push("  const summary = `${props.title}:${props.count}`;");
      if (hasEnv) {
        lines.push("  const mode = import.meta.env.MODE;");
        lines.push("  const label = import.meta.env.PUBLIC_LABEL;");
        lines.push("  const isDev = import.meta.env.DEV;");
        envEdits += 3;
      }
      lines.push("  return (");
      if (hasStyled) {
        lines.push(`    <${compName}Card className={props.active ? "on" : "off"}>`);
        lines.push(`      <${compName}Badge>{summary}</${compName}Badge>`);
        lines.push(`    </${compName}Card>`);
      } else if (hasReact) {
        lines.push(`    <section data-testid="${compName}-root" className="panel">`);
        lines.push(`      <header data-test-title="${compName}-hdr">{summary}</header>`);
        lines.push(`      <div data-test-body="${compName}-body">{props.count * 2}</div>`);
        lines.push("    </section>");
        reactEdits += 3;
      } else if (hasEnv) {
        lines.push('    <article className="env-panel">');
        lines.push("      <span>{mode}</span>");
        lines.push("      <span>{label}</span>");
        lines.push("      <span>{isDev ? 1 : 0}</span>");
        lines.push("      <span>{summary}</span>");
        lines.push("    </article>");
      } else {
        lines.push('    <div className="plain-panel">');
        lines.push("      <h3>{props.title}</h3>");
        lines.push("      <p>{summary}</p>");
        lines.push("    </div>");
      }
      lines.push("  );");
      lines.push("}");

      const src = lines.join("\n") + "\n";
      writeFileSync(join(featDir, `${compName}.tsx`), src);
      totalBytes += Buffer.byteLength(src);
      totalFiles += 1;

      barrelImports.push(`import { ${compName} } from "./${compName}";`);
      barrelUses.push(`  ${compName}({ title: "${compName}", count: ${c}, active: ${c % 2 === 0} })`);

      // Raw 0-edit counterpart (same module count & JSX/TS complexity, zero plugin hits)
      const rawSrc = [
        `export interface ${compName}Props {`,
        "  title: string;",
        "  count: number;",
        "  active?: boolean;",
        "}",
        `export function ${compName}(props: ${compName}Props) {`,
        "  const summary = `${props.title}:${props.count}`;",
        "  return (",
        '    <section className={props.active ? "on" : "off"}>',
        "      <h3>{props.title}</h3>",
        "      <p>{summary}</p>",
        "    </section>",
        "  );",
        "}",
        "",
      ].join("\n");
      writeFileSync(join(rawFeatDir, `${compName}.tsx`), rawSrc);
      rawBarrelImports.push(`import { ${compName} } from "./${compName}";`);
      rawBarrelUses.push(`  ${compName}({ title: "${compName}", count: ${c}, active: ${c % 2 === 0} })`);
    }

    const barrelSrc =
      barrelImports.join("\n") +
      `\nexport function render_${featName}() {\n  return [\n` +
      barrelUses.join(",\n") +
      "\n  ];\n}\n";
    writeFileSync(join(featDir, "index.ts"), barrelSrc);
    totalBytes += Buffer.byteLength(barrelSrc);
    totalFiles += 1;
    entryImports.push(`import { render_${featName} } from "./features/${featName}";`);
    entryUses.push(`  render_${featName}()`);

    const rawBarrelSrc =
      rawBarrelImports.join("\n") +
      `\nexport function render_${featName}() {\n  return [\n` +
      rawBarrelUses.join(",\n") +
      "\n  ];\n}\n";
    writeFileSync(join(rawFeatDir, "index.ts"), rawBarrelSrc);
    rawEntryImports.push(`import { render_${featName} } from "./raw-features/${featName}";`);
    rawEntryUses.push(`  render_${featName}()`);
  }

  const entrySrc =
    entryImports.join("\n") +
    "\nexport function bootstrap() {\n  return [\n" +
    entryUses.join(",\n") +
    "\n  ];\n}\nconsole.log(bootstrap().length);\n";
  writeFileSync(join(appDir, "src/index.tsx"), entrySrc);
  totalBytes += Buffer.byteLength(entrySrc);
  totalFiles += 1;

  const rawEntrySrc =
    rawEntryImports.join("\n") +
    "\nexport function bootstrap() {\n  return [\n" +
    rawEntryUses.join(",\n") +
    "\n  ];\n}\nconsole.log(bootstrap().length);\n";
  writeFileSync(join(appDir, "src/index-raw.tsx"), rawEntrySrc);

  const meta = {
    ...expectedMeta,
    totalFiles,
    totalBytes,
    edits: {
      "styled-rspack": styledEdits,
      "react-rspack": reactEdits,
      "env-rspack": envEdits,
      "chain-rspack": styledEdits + reactEdits + envEdits,
      "chain-raw-rspack": 0,
      "empty-rspack": 0,
    },
  };
  writeFileSync(markerPath, JSON.stringify(meta, null, 2));
  return meta;
}

function buildLoaderOptions(mode, pluginNames) {
  const base = {
    comments: "none",
    jsx: { runtime: "automatic", development: false },
  };
  if (mode === "baseline") return base;
  if (mode === "native") {
    return {
      ...base,
      nativePlugins: pluginNames.map((p) => join(nativeDir, p + nativeSuffix)),
    };
  }
  if (mode === "wasm") {
    return {
      ...base,
      wasmPlugins: pluginNames.map((p) => join(wasmDir, `${p}.wasm`)),
    };
  }
  if (mode === "js") {
    return {
      ...base,
      jsPluginCallback: makeJsPluginCallback(pluginNames),
      jsPluginStages: 1,
    };
  }
  throw new Error(`Unknown mode: ${mode}`);
}

async function runSingleRspackBuild(rspack, scenario, mode, outDir) {
  const entry = scenario.raw ? "./src/index-raw.tsx" : "./src/index.tsx";
  const loaderOptions = buildLoaderOptions(mode, scenario.plugins);
  const config = {
    context: appDir,
    mode: "development",
    entry,
    devtool: false,
    cache: false,
    output: {
      path: outDir,
      filename: "main.js",
      clean: false,
    },
    resolve: {
      extensions: [".tsx", ".ts", ".jsx", ".js"],
    },
    optimization: {
      minimize: false,
    },
    module: {
      rules: [
        {
          test: /\.[jt]sx?$/,
          exclude: /node_modules/,
          loader: "builtin:swc-next-loader",
          options: loaderOptions,
        },
      ],
    },
  };

  const t0 = performance.now();
  const compiler = rspack(config);
  const stats = await new Promise((resolvePromise, rejectPromise) => {
    compiler.run((err, st) => {
      if (err) return rejectPromise(err);
      resolvePromise(st);
    });
  });
  const elapsedMs = performance.now() - t0;
  await new Promise((resolvePromise, rejectPromise) => {
    compiler.close((err) => (err ? rejectPromise(err) : resolvePromise()));
  });

  if (stats.hasErrors()) {
    const info = stats.toJson({ all: false, errors: true });
    throw new Error(
      `Rspack build failed (${scenario.name}/${mode}): ${info.errors.map((e) => e.message).join("\n")}`,
    );
  }
  return { elapsedMs, bundlePath: join(outDir, "main.js") };
}

function summarize(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const mean = values.reduce((a, b) => a + b, 0) / values.length;
  const q = (p) => {
    const pos = (sorted.length - 1) * p;
    const lo = Math.floor(pos);
    const hi = Math.ceil(pos);
    return sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo);
  };
  return { n: values.length, mean, p10: q(0.1), p50: q(0.5), p90: q(0.9) };
}

function renderSvgChart(scenarioEntry) {
  const { measurements } = scenarioEntry;
  const rows = [
    { label: "No plugin", key: "baseline", color: "#80868b" },
    { label: "JS (Rspack)", key: "js", color: "#3b82f6" },
    { label: "Native (Rspack)", key: "native", color: "#22c55e" },
    { label: "Wasm (Rspack)", key: "wasm", color: "#a855f7" },
  ];
  const panels = [
    { title: "Warm build (Real Rspack p50) · ms", field: "warm", x: 16 },
    { title: "Cold build (Real Rspack p50) · ms", field: "cold", x: 356 },
  ];
  const barW = 165;
  const labelW = 110;
  const parts = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="690" height="142" viewBox="-4 -4 690 142" font-family="-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif">`,
    `<rect x="-4" y="-4" width="690" height="142" fill="#ffffff"/>`,
  ];
  for (const panel of panels) {
    parts.push(`<text x="${panel.x}" y="18" font-size="12.5" font-weight="600" fill="#1f2329">${panel.title}</text>`);
    const maxVal = Math.max(...rows.map((r) => measurements[r.key][panel.field].p50), 0.01);
    rows.forEach((r, idx) => {
      const y = 32 + idx * 24;
      const val = measurements[r.key][panel.field].p50;
      const w = Math.max(4, (val / maxVal) * barW);
      parts.push(`<text x="${panel.x + labelW - 8}" y="${y + 13}" font-size="11.5" fill="#4b5563" text-anchor="end">${r.label}</text>`);
      parts.push(`<rect x="${panel.x + labelW}" y="${y}" width="${w.toFixed(1)}" height="17" rx="4" fill="${r.color}"/>`);
      parts.push(`<text x="${(panel.x + labelW + w + 6).toFixed(1)}" y="${y + 13}" font-size="11.5" fill="#374151">${val.toFixed(1)}</text>`);
    });
  }
  parts.push("</svg>");
  return parts.join("\n");
}

const cmd = process.argv[2];

if (cmd === "verify") {
  const meta = ensureAppGenerated();
  const { rspack } = await import(rspackCorePath);
  const verifyRoot = join(artifacts, "rspack-verify-out");
  console.log(`Verifying real Rspack builtin:swc-next-loader on ${meta.totalFiles} modules (${(meta.totalBytes / 1024 / 1024).toFixed(2)} MB)...`);
  for (const scenario of SCENARIOS) {
    const hashes = {};
    const sizes = {};
    for (const mode of MODES) {
      const outDir = join(verifyRoot, scenario.name, mode);
      mkdirSync(outDir, { recursive: true });
      const { elapsedMs, bundlePath } = await runSingleRspackBuild(rspack, scenario, mode, outDir);
      const buf = readFileSync(bundlePath);
      hashes[mode] = createHash("sha256").update(buf).digest("hex");
      sizes[mode] = buf.length;
      if (mode === "native") {
        const text = buf.toString("utf8");
        if (!scenario.raw && scenario.plugins.includes("styled")) {
          assert.match(text, /displayName:\s*"Widget_0_0Card"/, "styled displayName missing");
        }
        if (!scenario.raw && scenario.plugins.includes("react")) {
          assert.doesNotMatch(text, /data-testid/, "data-testid not stripped");
        }
        if (!scenario.raw && scenario.plugins.includes("env")) {
          assert.doesNotMatch(text, /import\.meta\.env\.MODE/, "import.meta.env.MODE not replaced");
        }
      }
      console.log(`  ${scenario.name.padEnd(20)} | ${mode.padEnd(8)} | ${elapsedMs.toFixed(1).padStart(7)} ms | ${(buf.length / 1024 / 1024).toFixed(2)} MB | ${hashes[mode].slice(0, 12)}`);
    }
    assert.equal(hashes.wasm, hashes.native, `${scenario.name}: wasm bundle != native bundle`);
    assert.equal(hashes.js, hashes.native, `${scenario.name}: js bundle != native bundle`);
    if (scenario.raw || scenario.name === "empty-rspack") {
      assert.equal(hashes.baseline, hashes.native, `${scenario.name}: baseline bundle != native bundle`);
    } else {
      assert.notEqual(hashes.baseline, hashes.native, `${scenario.name}: plugin made no edits!`);
    }
  }
  console.log("ALL 6 SCENARIOS × 4 MODES BYTE-FOR-BYTE BUNDLE PARITY PASSED!");
} else if (cmd === "worker-warm") {
  const scenarioName = process.argv[3];
  const mode = process.argv[4];
  const rounds = Number(process.argv[5]);
  const warmup = Number(process.argv[6]);
  const scenario = SCENARIOS.find((s) => s.name === scenarioName);
  const { rspack } = await import(rspackCorePath);
  const outDir = join(artifacts, "rspack-bench-out", `warm-${scenarioName}-${mode}`);
  mkdirSync(outDir, { recursive: true });
  const records = [];
  for (let r = 0; r < warmup + rounds; r++) {
    if (typeof global.gc === "function") global.gc();
    await sleep(150);
    const { elapsedMs } =
      mode === "swc-loader"
        ? await runSingleSwcLoaderBuild(rspack, scenario.raw, outDir)
        : await runSingleRspackBuild(rspack, scenario, mode, outDir);
    if (r >= warmup) {
      records.push({ kind: "warm", round: r - warmup, scenario: scenarioName, mode, ms: elapsedMs });
    }
  }
  process.stdout.write(records.map((x) => JSON.stringify(x)).join("\n") + "\n");
} else if (cmd === "worker-cold") {
  const scenarioName = process.argv[3];
  const mode = process.argv[4];
  const procIndex = Number(process.argv[5]);
  const scenario = SCENARIOS.find((s) => s.name === scenarioName);
  const { rspack } = await import(rspackCorePath);
  const outDir = join(artifacts, "rspack-bench-out", `cold-${procIndex}-${scenarioName}-${mode}`);
  mkdirSync(outDir, { recursive: true });
  const { elapsedMs } =
    mode === "swc-loader"
      ? await runSingleSwcLoaderBuild(rspack, scenario.raw, outDir)
      : await runSingleRspackBuild(rspack, scenario, mode, outDir);
  process.stdout.write(JSON.stringify({ kind: "cold", process: procIndex, scenario: scenarioName, mode, ms: elapsedMs }) + "\n");
} else if (cmd === "bench") {
  const outDir = resolve(process.argv[3] || join(root, "plugin-bench/results-rspack-real"));
  mkdirSync(join(outDir, "charts"), { recursive: true });

  const meta = ensureAppGenerated();
  const rounds = Number(process.env.SWC_RSPACK_ROUNDS || 5);
  const warmup = Number(process.env.SWC_RSPACK_WARMUP || 1);
  const coldProcesses = Number(process.env.SWC_RSPACK_COLD_PROCESSES || 5);

  // Verify parity first
  const ver = spawnSync(process.execPath, [script, "verify"], { stdio: "inherit" });
  if (ver.status !== 0) process.exit(ver.status || 1);

  const allSamples = [];

  // Reference: stock builtin:swc-loader (no plugins) on the same 20k-module app
  {
    const res = spawnSync(
      process.execPath,
      ["--expose-gc", script, "worker-warm", "styled-rspack", "swc-loader", String(rounds), String(warmup)],
      { encoding: "utf8" },
    );
    if (res.status !== 0) { console.error(res.stderr); process.exit(res.status || 1); }
    for (const line of res.stdout.trim().split("\n").filter(Boolean)) allSamples.push(JSON.parse(line));
    for (let p = 0; p < coldProcesses; p++) {
      const cres = spawnSync(
        process.execPath,
        [script, "worker-cold", "styled-rspack", "swc-loader", String(p)],
        { encoding: "utf8" },
      );
      if (cres.status !== 0) { console.error(cres.stderr); process.exit(cres.status || 1); }
      allSamples.push(JSON.parse(cres.stdout.trim().split("\n").pop()));
    }
    console.log("ref builtin:swc-loader done");
  }

  // Isolated warm worker per (scenario, mode) so previous compiler drops never accumulate across 120 builds
  for (const scenario of SCENARIOS) {
    for (const mode of MODES) {
      const res = spawnSync(
        process.execPath,
        ["--expose-gc", script, "worker-warm", scenario.name, mode, String(rounds), String(warmup)],
        { encoding: "utf8" },
      );
      if (res.status !== 0) {
        console.error(res.stderr);
        process.exit(res.status || 1);
      }
      for (const line of res.stdout.trim().split("\n").filter(Boolean)) {
        allSamples.push(JSON.parse(line));
      }
    }
    console.log(`warm ${scenario.name} done`);
  }

  for (let p = 0; p < coldProcesses; p++) {
    for (const scenario of SCENARIOS) {
      for (const mode of MODES) {
        const res = spawnSync(process.execPath, [script, "worker-cold", scenario.name, mode, String(p)], {
          encoding: "utf8",
        });
        if (res.status !== 0) {
          console.error(res.stderr);
          process.exit(res.status || 1);
        }
        const line = res.stdout.trim().split("\n").pop();
        allSamples.push(JSON.parse(line));
      }
    }
    console.log(`cold ${p + 1}/${coldProcesses}`);
  }

  writeFileSync(join(outDir, "samples.jsonl"), allSamples.map((x) => JSON.stringify(x)).join("\n") + "\n");
  writeFileSync(
    join(outDir, "environment.json"),
    JSON.stringify(
      {
        measuredAt: new Date().toISOString(),
        platform: process.platform,
        release: release(),
        arch: arch(),
        cpu: cpus()[0]?.model,
        logicalCpus: cpus().length,
        memoryGiB: Math.round(totalmem() / 1024 ** 3),
        node: process.version,
        modules: meta.totalFiles,
        totalBytes: meta.totalBytes,
        rounds,
        warmup,
        coldProcesses,
      },
      null,
      2,
    ),
  );

  const swcLoaderRef = {
    warm: summarize(allSamples.filter((s) => s.kind === "warm" && s.mode === "swc-loader").map((s) => s.ms)),
    cold: summarize(allSamples.filter((s) => s.kind === "cold" && s.mode === "swc-loader").map((s) => s.ms)),
  };

  const summary = SCENARIOS.map((scenario) => {
    const measurements = {};
    for (const mode of MODES) {
      const warmVals = allSamples.filter((s) => s.kind === "warm" && s.scenario === scenario.name && s.mode === mode).map((s) => s.ms);
      const coldVals = allSamples.filter((s) => s.kind === "cold" && s.scenario === scenario.name && s.mode === mode).map((s) => s.ms);
      measurements[mode] = { warm: summarize(warmVals), cold: summarize(coldVals) };
    }
    const natW = measurements.native.warm.p50;
    const natC = measurements.native.cold.p50;
    for (const mode of MODES) {
      measurements[mode].warmRatio = measurements[mode].warm.p50 / natW;
      measurements[mode].coldRatio = measurements[mode].cold.p50 / natC;
    }
    const entry = {
      name: scenario.name,
      label: scenario.label,
      files: meta.totalFiles,
      bytes: meta.totalBytes,
      edits: meta.edits[scenario.name],
      measurements,
    };
    writeFileSync(join(outDir, "charts", `${scenario.name}.svg`), renderSvgChart(entry));
    return entry;
  });

  writeFileSync(join(outDir, "summary.json"), JSON.stringify({ swcLoaderRef, scenarios: summary }, null, 2));

  const fmt = (stat) => `${stat.p50.toFixed(1)} (mean ${stat.mean.toFixed(1)}) [${stat.p10.toFixed(1)}–${stat.p90.toFixed(1)}]`;
  const mdLines = [
    "# Real Rspack `builtin:swc-next-loader` End-to-End Timings",
    "",
    `App: real bundleable React + TypeScript SPA (**${meta.totalFiles.toLocaleString()} modules**, **${(meta.totalBytes / 1024 / 1024).toFixed(2)} MB**).`,
    `Full Rspack build (module resolution + \`builtin:swc-next-loader\` + JS parsing + module graph + chunking + bundle codegen + emit to disk, \`cache: false\`).`,
    "",
    `Stock Rspack \`builtin:swc-loader\` (no plugins) reference: Warm p50 **${swcLoaderRef.warm.p50.toFixed(1)} ms** (mean ${swcLoaderRef.warm.mean.toFixed(1)} ms), Cold p50 **${swcLoaderRef.cold.p50.toFixed(1)} ms** (mean ${swcLoaderRef.cold.mean.toFixed(1)} ms).`,
    "",
    `Samples: ${allSamples.length} (${rounds} warm rounds + ${coldProcesses} cold processes per scenario/path). Primary value is **p50 (median)** in **ms / full build**.`,
    "",
    "| Workload (edits) | Path | Warm build (p50) | Warm vs. Native | Cold build (p50) | Cold vs. Native |",
    "| --- | --- | ---: | ---: | ---: | ---: |",
  ];
  const modeLabel = { baseline: "No plugin", js: "JS", native: "Native", wasm: "Wasm" };
  for (const s of summary) {
    for (const mode of ["baseline", "js", "native", "wasm"]) {
      const m = s.measurements[mode];
      mdLines.push(
        `| ${s.label} (${s.edits}) | ${modeLabel[mode]} | ${fmt(m.warm)} | ${m.warmRatio.toFixed(2)}× | ${fmt(m.cold)} | ${m.coldRatio.toFixed(2)}× |`,
      );
    }
  }
  writeFileSync(join(outDir, "timings.md"), mdLines.join("\n") + "\n");
  console.log(`Done! Summary written to ${outDir}`);
} else {
  console.error("Usage: node plugin-bench/run-rspack-real.mjs <verify|bench> [outDir]");
  process.exit(1);
}
