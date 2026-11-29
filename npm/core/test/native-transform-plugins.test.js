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

function compileCFixture(name, ...flags) {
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

function buildRustFixture() {
  const manifest = fileURLToPath(new URL("./fixtures/transform-plugin/Cargo.toml", import.meta.url));
  const targetDir = fileURLToPath(new URL("../../../target/test-plugin-fixtures", import.meta.url));
  execFileSync(process.env.CARGO || "cargo", [
    "build", "--manifest-path", manifest, "--target-dir", targetDir, "--release",
  ], { stdio: "inherit" });
  const suffix = process.platform === "darwin" ? ".dylib" : ".so";
  return join(targetDir, "release", `libswc_next_test_transform_plugin${suffix}`);
}

const library = directory && buildRustFixture();
const incompatible = directory && compileCFixture("incompatible");
const missingInit = directory && compileCFixture("missing-init", "-DFIXTURE_MISSING_INIT");

for (const [name, transformSync] of [["core", core], ["transformer", standalone]]) {
  describe(`${name} native transform plugins`, () => {
    test("validates options without changing the empty-list behavior", () => {
      const input = "const value = 1;";
      assert.deepEqual(transformSync(input, { nativePlugins: [] }), transformSync(input));
      assert.throws(() => transformSync(input, { nativePlugins: true }), /must be an array/);
      assert.throws(() => transformSync(input, { nativePlugins: [null] }), /path, tuple, or descriptor/);
      assert.throws(() => transformSync(input, { nativePlugins: [["/x", 123]] }), /config must be a string or object/);
      assert.throws(() => transformSync(input, { nativePlugins: [{ path: "/x", stage: "bad" }] }), /afterParse.*beforeCodegen/);
      assert.throws(() => transformSync(input, { nativePlugins: [], plugins: [] }), /cannot be combined/);
    });

    test("rejects a native library on Wasm", { skip: !isWasm }, () => {
      assert.throws(() => transformSync("1;", { nativePlugins: ["/missing"] }), /requires the native Node.js binding/);
    });

    test("edits AST in place with config, filename, stages, source maps and comments", { skip: !library }, () => {
      const source = "/* café */ export const value: number = 0x29;";
      const options = { filename: "input.ts", sourceMap: true };
      const baseline = transformSync(source, options);
      const output = transformSync(source, { ...options, nativePlugins: [library, library] });
      assert.match(output.code, /\/\* café \*\/.*\s*export const value = 43;/);
      assert.deepEqual(JSON.parse(output.map).sources, ["input.ts"]);
      assert.deepEqual(JSON.parse(output.map).sourcesContent, [source]);
      assert.deepEqual(JSON.parse(output.map).mappings, JSON.parse(baseline.map).mappings);
      assert.deepEqual(output.diagnostics, []);

      // Tuple string & JSON object configs
      assert.equal(transformSync("20;", { nativePlugins: [[library, "add"], [library, "double"]] }).code, "42;\n");
      assert.equal(transformSync("20;", { nativePlugins: [[library, { delta: 5 }]] }).code, "25;\n");

      // Filename & stage metadata
      assert.equal(
        transformSync("const f = __FILE__;", { filename: "src/app.ts", nativePlugins: [[library, "filename-tag"]] }).code,
        'const f = "src/app.ts";\n',
      );
      assert.equal(
        transformSync("const x: number = 1; const a = __AFTER_PARSE__; const b = __BEFORE_CODEGEN__;", {
          filename: "input.ts",
          nativePlugins: [
            { path: library, config: "stage-tag", stage: "afterParse" },
            { path: library, config: "stage-tag", stage: "beforeCodegen" },
          ],
        }).code,
        'const x = 1;\nconst a = "afterParse";\nconst b = "beforeCodegen";\n',
      );

      assert.deepEqual(transformSync("debugger;", { nativePlugins: [library] }), transformSync("debugger;"));
    });

    test("reports load and transform failures without continuing", { skip: !library }, () => {
      const missing = join(directory, "missing-library");
      assert.throws(() => transformSync("1;", { nativePlugins: ["relative"] }), /absolute library path/);
      assert.throws(() => transformSync("1;", { nativePlugins: [missing] }), /missing-library/);
      assert.throws(() => transformSync("1;", { nativePlugins: [missingInit] }), /missing swc_next_plugin_init_v2/);
      assert.throws(() => transformSync("1;", { nativePlugins: [incompatible] }), /initialization failed/);
      assert.throws(() => transformSync("1;", { nativePlugins: [[library, "diagnostic"]] }), /fixture rejected input/);
      assert.deepEqual(transformSync("const = 1;", { nativePlugins: [missing] }), transformSync("const = 1;"));
    });
  });
}
