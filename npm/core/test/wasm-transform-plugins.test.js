import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test, { after, describe } from "node:test";
import { fileURLToPath } from "node:url";
import { transformSync as core } from "@swc-next/core";
import { transformSync as standalone } from "@swc-next/transformer";

const isWasm = ["error", "true"].includes(process.env.NAPI_RS_FORCE_WASI);
const directory = !isWasm && mkdtempSync(join(tmpdir(), "swc-next-wasm-plugins-"));
if (directory) after(() => rmSync(directory, { recursive: true, force: true }));

function compileMinimal(name, ...flags) {
  const output = join(directory, `${name}.wasm`);
  execFileSync(process.env.RUSTC || "rustc", [
    "--edition=2024", "--crate-type=cdylib", "--target=wasm32-unknown-unknown", "-O",
    ...flags, fileURLToPath(new URL("./fixtures/wasm-transform-plugin.rs", import.meta.url)),
    "-o", output,
  ]);
  return output;
}

function buildRustFixture() {
  const manifest = fileURLToPath(new URL("./fixtures/transform-plugin/Cargo.toml", import.meta.url));
  const targetDir = fileURLToPath(new URL("../../../target/test-plugin-fixtures", import.meta.url));
  execFileSync(process.env.CARGO || "cargo", [
    "build", "--manifest-path", manifest, "--target-dir", targetDir,
    "--target", "wasm32-unknown-unknown", "--release",
  ], { stdio: "inherit" });
  return join(targetDir, "wasm32-unknown-unknown", "release", "swc_next_test_transform_plugin.wasm");
}

const plugin = directory && buildRustFixture();
const incompatibleAbi = directory && compileMinimal("incompatible-abi", "--cfg=invalid_abi");
const incompatibleFingerprint = directory && compileMinimal("incompatible-fp", "--cfg=invalid_fingerprint");

for (const [name, transformSync] of [["core", core], ["transformer", standalone]]) {
  describe(`${name} Wasm transform plugins`, () => {
    test("validates options and treats the empty list as no plugins", () => {
      assert.deepEqual(transformSync("1;", { wasmPlugins: [] }), transformSync("1;"));
      assert.throws(() => transformSync("1;", { wasmPlugins: false }), /must be an array/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [["path", 123]] }), /config must be a string or object/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [{ path: "/x", stage: "bad" }] }), /afterParse.*beforeCodegen/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [], plugins: [] }), /cannot be combined/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [], nativePlugins: [] }), /cannot be combined/);
    });

    test("rejects a nonempty list on a Wasm host", { skip: !isWasm }, () => {
      assert.throws(() => transformSync("1;", { wasmPlugins: [["/unused", ""]] }), /native Node.js binding/);
    });

    test("every guest reads the full AST, supports config/filename/stages, and isolates instances", { skip: isWasm }, () => {
      const source = "/* café */ export const answer: number = 20;";
      const options = { filename: "input.ts", sourceMap: true };
      const output = transformSync(source, { ...options, wasmPlugins: [[plugin, "add"], [plugin, "double"]] });
      const reverse = transformSync(source, { ...options, wasmPlugins: [[plugin, "double"], [plugin, "add"]] });
      assert.match(output.code, /\/\* café \*\/[\s\S]*export const answer = 42;/);
      assert.match(reverse.code, /export const answer = 41;/);
      assert.deepEqual(JSON.parse(output.map).sourcesContent, [source]);
      assert.deepEqual(output.diagnostics, []);

      // String path shorthand and JSON object config
      assert.equal(transformSync("20;", { wasmPlugins: [plugin] }).code, "21;\n");
      assert.equal(transformSync("20;", { wasmPlugins: [[plugin, { delta: 5 }]] }).code, "25;\n");

      // Filename & stage metadata
      assert.equal(
        transformSync("const f = __FILE__;", { filename: "src/app.ts", wasmPlugins: [[plugin, "filename-tag"]] }).code,
        'const f = "src/app.ts";\n',
      );
      assert.equal(
        transformSync("const x: number = 1; const a = __AFTER_PARSE__; const b = __BEFORE_CODEGEN__;", {
          filename: "input.ts",
          wasmPlugins: [
            { path: plugin, config: "stage-tag", stage: "afterParse" },
            { path: plugin, config: "stage-tag", stage: "beforeCodegen" },
          ],
        }).code,
        'const x = 1;\nconst a = "afterParse";\nconst b = "beforeCodegen";\n',
      );

      assert.deepEqual(transformSync(source, { ...options, wasmPlugins: [[plugin, "empty"]] }), transformSync(source, options));
      // Thread-local instance reuse across sequential passes
      const firstCount = Number(transformSync("0;", { wasmPlugins: [[plugin, "count"]] }).code.replace(/;\s*$/, ""));
      const secondCount = Number(transformSync("0;", { wasmPlugins: [[plugin, "count"]] }).code.replace(/;\s*$/, ""));
      assert.equal(secondCount, firstCount + 1);
    });

    test("reports traps, fuel exhaustion, ABI mismatches and missing modules", { skip: isWasm }, () => {
      for (const [config, error] of [
        ["trap", /unreachable/],
        ["diagnostic", /fixture rejected input/],
        ["fuel", /fuel/],
      ]) {
        assert.throws(
          () => transformSync("1;", { wasmPlugins: [[plugin, "add"], [plugin, config], ["/not-reached", ""]] }),
          failure => /plugin #1/.test(failure.message) && error.test(failure.message),
        );
        // After a trap/error, the discarded instance is replaced with a fresh one on the next call.
        assert.equal(transformSync("0;", { wasmPlugins: [[plugin, "count"]] }).code, "1;\n");
      }
      assert.throws(() => transformSync("1;", { wasmPlugins: [[incompatibleAbi, "add"]] }), /unsupported Wasm transform plugin ABI/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [[incompatibleFingerprint, "add"]] }), /incompatible Wasm transform plugin AST layout/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [["relative", ""]] }), /absolute/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [["/missing-wasm-fixture", ""]] }), /missing-wasm-fixture/);
      assert.deepEqual(transformSync("const = 1;", { wasmPlugins: [["/missing-wasm-fixture", ""]] }), transformSync("const = 1;"));
    });
  });
}
