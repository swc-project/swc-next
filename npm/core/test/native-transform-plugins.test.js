import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test, { after, describe } from "node:test";
import { transformSync as core } from "@swc-next/core";
import { transformSync as standalone } from "@swc-next/transformer";

const isWasm = ["error", "true"].includes(process.env.NAPI_RS_FORCE_WASI);
const canBuildFixture = process.platform === "darwin" || process.platform === "linux";
const directory = !isWasm && canBuildFixture
  ? mkdtempSync(join(tmpdir(), "swc-next-native-plugins-"))
  : undefined;
if (directory) after(() => rmSync(directory, { recursive: true, force: true }));

function compileFixture(name, ...flags) {
  const isDarwin = process.platform === "darwin";
  const path = join(directory, `${name}${isDarwin ? ".dylib" : ".so"}`);
  const include = fileURLToPath(new URL("../../../crates/swc/include", import.meta.url));
  const fixture = fileURLToPath(new URL("./fixtures/native-transform-plugin.c", import.meta.url));
  execFileSync(process.env.CC || "cc", [
    "-std=c11", ...(isDarwin ? ["-dynamiclib"] : ["-shared", "-fPIC"]),
    "-I", include, ...flags, fixture, "-o", path,
  ]);
  return path;
}

const library = directory && compileFixture("increment");
const incompatible = directory && compileFixture("incompatible", "-DFIXTURE_ABI_VERSION=2");
const missingInit = directory && compileFixture("missing-init", "-DFIXTURE_MISSING_INIT");

for (const [name, transformSync] of [["core", core], ["transformer", standalone]]) {
  describe(`${name} native transform plugins`, () => {
    test("validates options without changing the empty-list behavior", () => {
      const input = "const value = 1;";
      assert.deepEqual(transformSync(input, { nativePlugins: [] }), transformSync(input));
      assert.throws(() => transformSync(input, { nativePlugins: true }), /must be an array/);
      assert.throws(() => transformSync(input, { nativePlugins: [null] }), /absolute library paths/);
      assert.throws(() => transformSync(input, { nativePlugins: [], plugins: [] }), /cannot be combined/);
    });

    test("rejects a native library on Wasm", { skip: !isWasm }, () => {
      assert.throws(() => transformSync("1;", { nativePlugins: ["/missing"] }), /requires the native Node.js binding/);
    });

    test("edits the same AST before lowering and retains output metadata", { skip: !library }, () => {
      const source = "/* café */ export const value: number = 0x29;";
      const options = { filename: "input.ts", sourceMap: true };
      const baseline = transformSync(source, options);
      const output = transformSync(source, { ...options, nativePlugins: [library, library] });
      assert.match(output.code, /\/\* café \*\/.*\s*export const value = 43;/);
      assert.deepEqual(JSON.parse(output.map).sources, ["input.ts"]);
      assert.deepEqual(JSON.parse(output.map).sourcesContent, [source]);
      assert.deepEqual(JSON.parse(output.map).mappings, JSON.parse(baseline.map).mappings);
      assert.deepEqual(output.diagnostics, []);
      assert.equal(transformSync("[1, 2];", { nativePlugins: [library] }).code, "[2, 3];\n");
      assert.deepEqual(transformSync("debugger;", { nativePlugins: [library] }), transformSync("debugger;"));
    });

    test("reports load and transform failures without continuing", { skip: !library }, () => {
      const missing = join(directory, "missing-library");
      assert.throws(() => transformSync("1;", { nativePlugins: ["relative"] }), /absolute library path/);
      assert.throws(() => transformSync("1;", { nativePlugins: [missing] }), /missing-library/);
      assert.throws(() => transformSync("1;", { nativePlugins: [missingInit] }), /missing swc_next_plugin_init_v1/);
      assert.throws(() => transformSync("1;", { nativePlugins: [incompatible] }), /initialization failed/);
      assert.throws(() => transformSync("98;", { nativePlugins: [library] }), /invalid numeric edit/);
      assert.throws(() => transformSync("99;", { nativePlugins: [library] }), /invalid numeric edit/);
      assert.throws(() => transformSync("100;", { nativePlugins: [library] }), /transform failed/);
      assert.throws(() => transformSync("type Literal = 100;", { filename: "input.ts", nativePlugins: [library] }), /transform failed/);
      assert.deepEqual(transformSync("const = 1;", { nativePlugins: [missing] }), transformSync("const = 1;"));
    });
  });
}
