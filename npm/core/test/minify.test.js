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

test("minify transports nested configurations", () => {
  const source = "/* comment */ export function add(first, second) { return first + second; }";
  for (const minify of minifiers) {
    const defaults = minify(source);
    assert.equal("diagnostics" in defaults, false);
    assert.match(defaults.code, /^export function add\(\w,\w\)\{return \w\+\w\}$/);

    const pretty = minify(source, { generator: { minify: false } });
    assert.match(pretty.code, /^export function add\(\w, \w\) \{\n/);

    const comments = minify(source, { comments: "all", minifier: { mangle: false } });
    assert.deepEqual(comments, {
      code: "/* comment */export function add(first,second){return first+second}",
    });

    const disabled = minify(source, { minifier: { compress: false, mangle: false } });
    assert.deepEqual(disabled, {
      code: "export function add(first,second){return first+second}",
    });

    const ascii = minify('export const value = "雪";', {
      generator: { asciiOnly: true, minify: false },
    });
    assert.equal(ascii.code, 'export const value = "\\u96EA";\n');
  }
});

test("minify forwards minifier options", () => {
  for (const minify of minifiers) {
    const dropConsole = minify("console.log(1); debugger;", {
      minifier: { compress: { dropConsole: true, dropDebugger: false } },
    });
    assert.equal(dropConsole.code, "debugger;");

    const keepFnNames = minify("export const f = function named() {};", {
      minifier: { keepFnNames: true },
    });
    assert.equal(keepFnNames.code, "export const f=function named(){};");

    const keepClassNames = minify("export const C = class Named {};", {
      minifier: { keepClassNames: true },
    });
    assert.equal(keepClassNames.code, "export const C=class Named{};");

    const unused = minify("export function f() { const value = 1; }", {
      minifier: { compress: { unused: false }, mangle: false },
    });
    assert.equal(unused.code, "export function f(){let value=1}");

    const defined = minify(
      "export const a = A, b = B, c = C, d = D, e = typeof window, f = import.meta.env.MODE;",
      {
        minifier: {
          define: {
            A: JSON.stringify("雪"),
            B: "false",
            C: "1.5",
            D: "null",
            "typeof window": JSON.stringify("object"),
            "import.meta.env.MODE": JSON.stringify("prod"),
          },
        },
      },
    );
    assert.equal(defined.code, 'export const a="雪",b=!1,c=1.5,d=null,e="object",f="prod";');

    const pureFuncs = minify("pure(1); other(2);", {
      minifier: { compress: { pureFuncs: ["pure"] } },
    });
    assert.equal(pureFuncs.code, "other(2);");

    const source = "const longName = 1; console.log(longName);";
    const topLevel = minify(source, {
      minifier: { compress: false, topLevel: true },
    });
    assert.equal(topLevel.code, "const o=1;console.log(o);");

    const reserved = minify(source, {
      minifier: { compress: false, topLevel: true, mangle: { reserved: ["longName"] } },
    });
    assert.equal(reserved.code, "const longName=1;console.log(longName);");

    const props = minify("export const a = { _b: 1, _c: 2, _d: 3, __e: 4, f: 5 }; a['_c'];", {
      minifier: {
        compress: false,
        mangle: { props: { regex: "^_", excludeRegex: "^__", reserved: ["_b"] } },
      },
    });
    assert.equal(props.code, 'export const a={_b:1,_c:2,a:3,__e:4,f:5};a["_c"];');

    const quotedProps = minify("export const a = { _c: 1 }; a['_c'];", {
      minifier: {
        compress: false,
        mangle: { props: { regex: "^_", mangleQuoted: true } },
      },
    });
    assert.equal(quotedProps.code, 'export const a={a:1};a["a"];');
  }
});

test("minify forwards the output target", () => {
  const source = "export function f(x) { return x || (x = init()); }";
  for (const minify of minifiers) {
    const modern = minify(source, { minifier: { target: "es2021" } });
    assert.match(modern.code, /\|\|=/);

    const older = minify(source, { minifier: { target: "es2020" } });
    assert.doesNotMatch(older.code, /\|\|=/);

    const disabled = minify(source, { minifier: { target: "esnext", compress: false } });
    assert.doesNotMatch(disabled.code, /\|\|=/);

    assert.throws(() => minify(source, { target: "es2021" }), TypeError);
    assert.throws(() => minify(source, { minifier: { target: "latest" } }), TypeError);
  }
});

test("minify forwards parser options and infers sourceType from filename", () => {
  const iife = '(() => { "use strict"; a(); })();';
  const sloppy = "var x = { a: 1 }; with (x) { f(a); }";
  for (const minify of minifiers) {
    assert.equal(minify(iife).code, '(()=>{"use strict";a()})();');
    assert.equal(minify(iife, { filename: "bundle.mjs" }).code, "a();");
    assert.equal(
      minify(iife, { filename: "bundle.mjs", parser: { sourceType: "script" } }).code,
      '(()=>{"use strict";a()})();',
    );
    assert.equal(
      minify(iife, { filename: "bundle.js", parser: { sourceType: "module" } }).code,
      "a();",
    );
    assert.match(minify(sloppy, { filename: "bundle.js" }).code, /with\(/);
    assert.throws(
      () => minify(sloppy, { parser: { sourceType: "module", semanticErrors: true } }),
      SyntaxError,
    );
    assert.throws(
      () => minify("let a = 1; let a = 2;", { parser: { semanticErrors: true } }),
      SyntaxError,
    );
    assert.equal(
      minify("/* #__PURE__ */ foo();", { parser: { comments: "none" } }).code,
      "foo();",
    );
    assert.equal(
      minify("(a + b);", {
        parser: { preserveParens: true },
        minifier: { compress: false, mangle: false },
      }).code,
      "(a+b);",
    );
  }
});

test("minify transports source maps and diagnostics", () => {
  const source = "export const value = 1;";
  const filename = "雪🌍.js";
  for (const minify of minifiers) {
    const output = minify(source, { sourceMap: true, filename });
    assert.equal(output.code, "export const value=1;");
    assert.equal(output.map.version, 3);
    assert.deepEqual(output.map.sources, [filename]);
    assert.deepEqual(output.map.sourcesContent, [source]);
    assert.deepEqual(output.map.names, []);
    assert.equal(typeof output.map.mappings, "string");
    assert.equal("diagnostics" in output, false);

    const mangled = minify("export function f(value) { return value; }", {
      sourceMap: true,
      filename,
      minifier: { mangle: true },
    });
    assert.deepEqual(mangled.map.names, ["value"]);

    assert.throws(
      () => minify("/* 雪🌍 */ const = 1;", { filename: "broken.js" }),
      (error) => {
        assert.ok(error instanceof SyntaxError);
        assert.match(error.message, /^broken\.js:1:17:/);
        assert.equal(error.diagnostics[0].severity, "error");
        assert.equal(error.diagnostics[0].start, 16);
        assert.equal(error.diagnostics[0].end, 17);
        return true;
      },
    );

    assert.throws(
      () =>
        minify("const x = 1;", {
          minifier: { define: { __DEV__: "const x = 1" } },
        }),
      (error) => {
        assert.ok(error instanceof SyntaxError);
        assert.equal(error.diagnostics[0].severity, "error");
        assert.equal(typeof error.diagnostics[0].help, "string");
        return true;
      },
    );

    assert.throws(
      () =>
        minify("export const a = { _b: 1 };", {
          minifier: { mangle: { props: { regex: "(?=_)" } } },
        }),
      (error) => {
        assert.ok(error instanceof SyntaxError);
        assert.equal(error.diagnostics[0].severity, "error");
        assert.equal(typeof error.diagnostics[0].help, "string");
        return true;
      },
    );
  }

  const packed = minifyNative(
    encodeSource("const = 1;"),
    "const = 1;".length,
    encodeMinifyApiOptions({ sourceMap: true }),
  );
  assert.ok(packed instanceof Uint8Array);
});

test("minify validates configuration values", () => {
  for (const minify of minifiers) {
    assert.throws(() => minify("", { unknownOption: true }), TypeError);

    assert.throws(() => minify("", { parser: true }), TypeError);

    assert.throws(() => minify("", { parser: { unknownOption: true } }), TypeError);

    assert.throws(() => minify("", { parser: { sourceType: "esm" } }), TypeError);

    assert.throws(() => minify("", { comments: "some" }), TypeError);

    assert.throws(() => minify("", { generator: { minify: 1 } }), TypeError);

    assert.throws(() => minify("", { minifier: true }), TypeError);

    assert.throws(() => minify("", { minifier: { unknownOption: true } }), TypeError);

    assert.throws(() => minify("", { minifier: { define: false } }), TypeError);

    assert.throws(() => minify("", { minifier: { define: { A: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { keepFnNames: 1 } }), TypeError);

    assert.throws(() => minify("", { minifier: { keepClassNames: 1 } }), TypeError);

    assert.throws(() => minify("", { minifier: { topLevel: 1 } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: "yes" } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { unknownOption: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { defines: { A: "1" } } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { keepFnNames: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { topLevel: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { unused: 1 } } }), TypeError);

    assert.throws(() => minify("", { minifier: { compress: { pureFuncs: [1] } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { keepFnNames: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { topLevel: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { reserved: "a" } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { props: true } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { props: {} } } }), TypeError);

    assert.throws(() => minify("", { minifier: { mangle: { props: { regex: 1 } } } }), TypeError);

    assert.throws(
      () => minify("", { minifier: { mangle: { props: { regex: "^_", excludeRegex: 1 } } } }),
      TypeError,
    );

    assert.throws(
      () => minify("", { minifier: { mangle: { props: { regex: "^_", mangleQuoted: 1 } } } }),
      TypeError,
    );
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
    assert.deepEqual(minifySync("export const value = 1;"), {
      code: "export const value=1;",
    });
  `], { stdio: "pipe" });
});
