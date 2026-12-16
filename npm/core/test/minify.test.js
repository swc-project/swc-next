import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import test from "node:test";

import { encodeSource } from "@swc-next/protocol/source";
import { encodeMinifyApiOptions } from "@swc-next/protocol/minify";
import { decodeJsOutput } from "@swc-next/protocol/output";
import { minifySync } from "@swc-next/minifier";
import { minifySync as minifyNative } from "../../minifier/dist/binding.js";

function minifyProtocol(source, options) {
  const config = encodeMinifyApiOptions(options);
  return decodeJsOutput(
    minifyNative(encodeSource(source), source.length, config),
    source,
    options?.filename,
  );
}

const minifiers = [minifySync, minifyProtocol];
const compact = { generator: { minify: true } };

test("minify transports nested configurations", () => {
  const source = "/* comment */ export function add(first, second) { return first + second; }";
  for (const minify of minifiers) {
    const defaults = minify(source);
    assert.deepEqual(defaults.diagnostics, []);
    assert.match(defaults.code, /^export function add\(\w, \w\) \{\n/);

    const comments = minify(source, { ...compact, comments: "all", minifier: { mangle: false } });
    assert.deepEqual(comments, {
      code: "/* comment */export function add(first,second){return first+second}",
      diagnostics: [],
    });

    const disabled = minify(source, { ...compact, minifier: { compress: false, mangle: false } });
    assert.deepEqual(disabled, {
      code: "export function add(first,second){return first+second}",
      diagnostics: [],
    });

    const ascii = minify('export const value = "雪";', { generator: { asciiOnly: true } });
    assert.equal(ascii.code, 'export const value = "\\u96EA";\n');
  }
});

test("minify forwards minifier options", () => {
  for (const minify of minifiers) {
    const dropConsole = minify("console.log(1); debugger;", {
      ...compact,
      minifier: { compress: { dropConsole: true, dropDebugger: false } },
    });
    assert.equal(dropConsole.code, "debugger;");

    const keepFnNames = minify("export const f = function named() {};", {
      ...compact,
      minifier: { compress: { keepFnNames: true }, mangle: { keepFnNames: true } },
    });
    assert.equal(keepFnNames.code, "export const f=function named(){};");

    const unused = minify("export function f() { const value = 1; }", {
      ...compact,
      minifier: { compress: { unused: false }, mangle: false },
    });
    assert.equal(unused.code, "export function f(){let value=1}");

    const defines = minify("export const a = A, b = B, c = C, d = D;", {
      ...compact,
      minifier: { compress: { defines: { A: "雪", B: false, C: 1.5, D: null } } },
    });
    assert.equal(defines.code, 'export const a="雪",b=!1,c=1.5,d=null;');

    const pureFuncs = minify("pure(1); other(2);", {
      ...compact,
      minifier: { compress: { pureFuncs: ["pure"] } },
    });
    assert.equal(pureFuncs.code, "other(2);");

    const source = "const longName = 1; console.log(longName);";
    const topLevel = minify(source, {
      ...compact,
      minifier: { compress: false, mangle: { topLevel: true } },
    });
    assert.equal(topLevel.code, "const o=1;console.log(o);");

    const reserved = minify(source, {
      ...compact,
      minifier: { compress: false, mangle: { topLevel: true, reserved: ["longName"] } },
    });
    assert.equal(reserved.code, "const longName=1;console.log(longName);");

    const props = minify("export const a = { _b: 1, _c: 2, _d: 3, e: 4 }; a['_c'];", {
      ...compact,
      minifier: {
        compress: false,
        mangle: { props: { regex: "^_", reserved: ["_b"], keepQuoted: true } },
      },
    });
    assert.equal(props.code, 'export const a={_b:1,_c:2,h:3,e:4};a["_c"];');
  }
});

test("minify forwards the output target", () => {
  const source = "export function f(x) { return x || (x = init()); }";
  for (const minify of minifiers) {
    const modern = minify(source, { ...compact, target: "es2021" });
    assert.match(modern.code, /\|\|=/);

    const older = minify(source, { ...compact, target: "esnext", minifier: { target: "es2020" } });
    assert.doesNotMatch(older.code, /\|\|=/);

    const disabled = minify(source, { ...compact, target: "esnext", minifier: { compress: false } });
    assert.doesNotMatch(disabled.code, /\|\|=/);

    assert.throws(() => minify(source, { target: "latest" }), TypeError);
  }
});

test("minify transports source maps and diagnostics", () => {
  const source = "export const value = 1;";
  const filename = "雪🌍.js";
  for (const minify of minifiers) {
    const output = minify(source, { sourceMap: true, filename });
    assert.equal(output.code, "export const value = 1;\n");
    assert.equal(output.map.version, 3);
    assert.deepEqual(output.map.sources, [filename]);
    assert.deepEqual(output.map.sourcesContent, [source]);
    assert.deepEqual(output.map.names, ["value"]);
    assert.equal(typeof output.map.mappings, "string");
    assert.deepEqual(output.diagnostics, []);

    const invalid = minify("/* 雪🌍 */ const = 1;");
    assert.equal(invalid.code, "");
    assert.equal(invalid.diagnostics[0].severity, "error");
    assert.equal(invalid.diagnostics[0].start, 16);
    assert.equal(invalid.diagnostics[0].end, 17);

    const regex = minify("export const a = { _b: 1 };", {
      minifier: { mangle: { props: { regex: "(?=_)" } } },
    });
    assert.equal(regex.code, "");
    assert.equal(regex.diagnostics[0].severity, "error");
    assert.equal(typeof regex.diagnostics[0].help, "string");
  }

  const packed = minifyNative(
    encodeSource("const = 1;"),
    "const = 1;".length,
    encodeMinifyApiOptions({ sourceMap: true }),
  );
  assert.ok(packed instanceof Uint8Array);
});

test("minify transports an input source map", () => {
  const source = "export const answer = 42;\n";
  const inputMap = {
    version: 3,
    sources: ["a.ts"],
    sourcesContent: ["export const answer: number = 42"],
    names: ["answer"],
    mappings: "AAAA,OAAO,MAAMA,SAAiB;",
  };
  const { sourcesContent, ...inputMapWithoutContent } = inputMap;
  for (const minify of minifiers) {
    const composed = minify(source, { sourceMap: true, inputSourceMap: JSON.stringify(inputMap) });
    assert.deepEqual(composed.diagnostics, []);
    assert.deepEqual(composed.map.sources, inputMap.sources);
    assert.deepEqual(composed.map.sourcesContent, sourcesContent);
    assert.equal(composed.map.ignoreList, undefined);

    const ignored = minify(source, {
      sourceMap: true,
      inputSourceMap: JSON.stringify({ ...inputMap, ignoreList: [0] }),
    });
    assert.deepEqual(ignored.map.ignoreList, [0]);

    const withoutContent = minify(source, {
      sourceMap: true,
      inputSourceMap: JSON.stringify(inputMapWithoutContent),
    });
    assert.deepEqual(withoutContent.map.sources, inputMap.sources);
    assert.deepEqual(withoutContent.map.sourcesContent, [null]);

    const invalid = minify(source, { sourceMap: true, filename: "b.js", inputSourceMap: "{" });
    assert.equal(invalid.diagnostics[0].severity, "warning");
    assert.deepEqual(invalid.map.sources, ["b.js"]);
    assert.deepEqual(invalid.map.sourcesContent, [source]);
  }
});

test("minify validates configuration values", () => {
  for (const minify of minifiers) {
    assert.throws(() => minify("", { unknownOption: true }), TypeError);

    assert.throws(() => minify("", { parser: {} }), TypeError);

    assert.throws(() => minify("", { comments: "some" }), TypeError);

    assert.throws(() => minify("", { inputSourceMap: {} }), TypeError);

    assert.throws(() => minify("", { generator: { minify: 1 } }), TypeError);

    assert.throws(() => minify("", { minifier: true }), TypeError);

    assert.throws(() => minify("", { minifier: { unknownOption: true } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: "yes" } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { unknownOption: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { unused: 1 } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { defines: { A: {} } } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { pureFuncs: [1] } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { reserved: "a" } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { props: { regex: 1 } } } }), TypeError);
  }
});

test("minify rejects malformed packed options", () => {
  const source = encodeSource("a;");
  const valid = encodeMinifyApiOptions({ minifier: { compress: { unused: true } } });
  assert.throws(() => minifyNative(source, 2, valid.subarray(0, valid.length - 1)));
  assert.throws(() => minifyNative(source, 2, new Uint8Array([...valid, 0])));
});

test("standalone minify loads without runtime protocol dependencies", () => {
  const entry = import.meta.resolve("@swc-next/minifier");
  execFileSync(process.execPath, ["--input-type=module", "--eval", `
    import assert from "node:assert/strict";
    import { registerHooks } from "node:module";
    registerHooks({
      load(url, context, nextLoad) {
        assert(!url.includes("/packages/protocol/"));
        return nextLoad(url, context);
      },
    });
    const { minifySync } = await import(${JSON.stringify(entry)});
    assert.deepEqual(minifySync("export const value = 1;", { generator: { minify: true } }), {
      code: "export const value=1;",
      diagnostics: [],
    });
  `], { stdio: "pipe" });
});
