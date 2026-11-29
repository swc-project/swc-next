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

function compile(name, ...flags) {
  const output = join(directory, `${name}.wasm`);
  execFileSync(process.env.RUSTC || "rustc", [
    "--edition=2024", "--crate-type=cdylib", "--target=wasm32-unknown-unknown", "-O",
    ...flags, fileURLToPath(new URL("./fixtures/wasm-transform-plugin.rs", import.meta.url)),
    "-o", output,
  ]);
  return output;
}

const plugin = directory && compile("numbers");
const incompatible = directory && compile("incompatible", "--cfg=invalid_abi");

for (const [name, transformSync] of [["core", core], ["transformer", standalone]]) {
  describe(`${name} Wasm transform plugins`, () => {
    test("validates options and treats the empty list as no plugins", () => {
      assert.deepEqual(transformSync("1;", { wasmPlugins: [] }), transformSync("1;"));
      assert.throws(() => transformSync("1;", { wasmPlugins: false }), /must be an array/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [["path", {}]] }), /config string/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [], plugins: [] }), /cannot be combined/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [], nativePlugins: [] }), /cannot be combined/);
    });

    test("rejects a nonempty list on a Wasm host", { skip: !isWasm }, () => {
      assert.throws(() => transformSync("1;", { wasmPlugins: [["/unused", ""]] }), /native Node.js binding/);
    });

    test("every guest reads the last AST and runs before lowering", { skip: isWasm }, () => {
      const source = "/* café */ export const answer: number = 20;";
      const options = { filename: "input.ts", sourceMap: true };
      const output = transformSync(source, { ...options, wasmPlugins: [[plugin, "add"], [plugin, "double"]] });
      const reverse = transformSync(source, { ...options, wasmPlugins: [[plugin, "double"], [plugin, "add"]] });
      assert.match(output.code, /\/\* café \*\/[\s\S]*export const answer = 42;/);
      assert.match(reverse.code, /export const answer = 41;/);
      assert.deepEqual(JSON.parse(output.map).sourcesContent, [source]);
      assert.deepEqual(output.diagnostics, []);
      assert.deepEqual(transformSync(source, { ...options, wasmPlugins: [[plugin, "empty"]] }), transformSync(source, options));
      assert.equal(transformSync("1;", { wasmPlugins: [[plugin, "fresh"], [plugin, "fresh"]] }).code, "3;\n");
    });

    test("reports traps, fuel exhaustion, invalid output and missing modules", { skip: isWasm }, () => {
      for (const [config, error] of [
        ["trap", /unreachable/], ["invalid-pointer", /outside memory/],
        ["invalid-target", /invalid AST handle/], ["diagnostic", /fixture rejected input/],
        ["truncated", /invalid edit count|truncated/], ["fuel", /fuel/],
      ]) {
        assert.throws(() => transformSync("1;", { wasmPlugins: [[plugin, "add"], [plugin, config], ["/not-reached", ""]] }),
          failure => /plugin #1/.test(failure.message) && error.test(failure.message));
      }
      assert.throws(() => transformSync("1;", { wasmPlugins: [[incompatible, "add"]] }), /unsupported Wasm transform plugin ABI/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [["relative", ""]] }), /absolute/);
      assert.throws(() => transformSync("1;", { wasmPlugins: [["/missing-wasm-fixture", ""]] }), /missing-wasm-fixture/);
      assert.deepEqual(transformSync("const = 1;", { wasmPlugins: [["/missing-wasm-fixture", ""]] }), transformSync("const = 1;"));
    });
  });
}
