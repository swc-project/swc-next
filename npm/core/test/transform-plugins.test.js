import assert from "node:assert/strict";
import test from "node:test";
import vm from "node:vm";

import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { transformSync as transformCore } from "@swc-next/core";
import { transformSync as transformStandalone } from "@swc-next/transformer";

const transforms = [
  ["@swc-next/core", transformCore],
  ["@swc-next/transformer", transformStandalone],
];

const removeDebuggerPlugin = {
  name: "remove-debugger",
  visitor: {
    DebuggerStatement(_node, ctx) {
      if (ctx.index !== null) ctx.remove();
      else ctx.replace({ type: "EmptyStatement" });
    },
  },
};

// Decode VLQ mappings into [{ genLine, genCol, mapped, srcLine, srcCol, nameIndex }].
function decodeSourceMapSegments(mappings) {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  const valueOf = new Int8Array(128).fill(-1);
  for (let i = 0; i < alphabet.length; i++) valueOf[alphabet.charCodeAt(i)] = i;

  const segments = [];
  let genLine = 0;
  let genCol = 0;
  let srcLine = 0;
  let srcCol = 0;
  let nameIndex = 0;
  let i = 0;

  const readVlq = () => {
    let result = 0;
    let shift = 0;
    while (true) {
      const digit = valueOf[mappings.charCodeAt(i++)];
      result += (digit & 31) << shift;
      if ((digit & 32) === 0) break;
      shift += 5;
    }
    return (result & 1) === 1 ? -(result >> 1) : result >> 1;
  };

  while (i < mappings.length) {
    const ch = mappings[i];
    if (ch === ";") {
      genLine++;
      genCol = 0;
      i++;
      continue;
    }
    if (ch === ",") {
      i++;
      continue;
    }
    genCol += readVlq();
    if (i >= mappings.length || mappings[i] === "," || mappings[i] === ";") {
      segments.push({ genLine, genCol, mapped: false });
      continue;
    }
    readVlq(); // source index delta
    srcLine += readVlq();
    srcCol += readVlq();
    let segName = null;
    if (i < mappings.length && mappings[i] !== "," && mappings[i] !== ";") {
      nameIndex += readVlq();
      segName = nameIndex;
    }
    segments.push({ genLine, genCol, mapped: true, srcLine, srcCol, nameIndex: segName });
  }
  return segments;
}

function lookupLineCol(segments, line, col) {
  let matched = null;
  for (const seg of segments) {
    if (seg.genLine !== line) continue;
    if (seg.genCol <= col) matched = seg;
    else break;
  }
  return matched;
}

test("transformSync plugins remove debugger and lower TypeScript", () => {
  for (const [, transformSync] of transforms) {
    const result = transformSync("const answer: number = 42; debugger;", {
      filename: "input.ts",
      plugins: [removeDebuggerPlugin],
    });
    assert.deepEqual(result, { code: "const answer = 42;\n", diagnostics: [] });

    const singleSlot = transformSync("if (ok) debugger;", {
      plugins: [removeDebuggerPlugin],
    });
    assert.deepEqual(singleSlot, { code: "if (ok) ;\n", diagnostics: [] });
  }
});

test("transformSync runs afterParse, built-in transforms, and beforeCodegen in order", () => {
  for (const [, transformSync] of transforms) {
    const events = [];
    const { code, diagnostics } = transformSync("const x: number = <div />;", {
      filename: "App.tsx",
      plugins: [
        {
          name: "inspect-after-parse",
          stage: "afterParse",
          visitor: {
            TSTypeAnnotation() {
              events.push("afterParse:TSTypeAnnotation");
            },
            JSXElement(node) {
              events.push(`afterParse:JSXElement:${node.openingElement.name.name}`);
              node.openingElement.name.name = "section";
            },
          },
        },
        {
          name: "inspect-before-codegen",
          stage: "beforeCodegen",
          visitor: {
            TSTypeAnnotation() {
              events.push("beforeCodegen:TSTypeAnnotation");
            },
            JSXElement() {
              events.push("beforeCodegen:JSXElement");
            },
            Literal(node) {
              if (node.value === "section") {
                events.push("beforeCodegen:section");
                node.value = "main";
                node.raw = '"main"';
              }
            },
          },
        },
      ],
    });
    assert.deepEqual(diagnostics, []);
    assert.deepEqual(events, [
      "afterParse:TSTypeAnnotation",
      "afterParse:JSXElement:div",
      "beforeCodegen:section",
    ]);
    assert.match(code, /"main"/);
    assert.doesNotMatch(code, /: number/);
    assert.doesNotMatch(code, /<div/);
  }
});

test("transformSync preserves pure annotations across beforeCodegen", () => {
  for (const [, transformSync] of transforms) {
    const { code } = transformSync("export const el = <div />;", {
      filename: "App.jsx",
      plugins: [
        {
          name: "noop-before-codegen",
          stage: "beforeCodegen",
          visitor: {},
        },
      ],
    });
    assert.match(code, /\/\* #__PURE__ \*\//);
  }
});

test("same-stage plugins share one pass in plugin order with shared controls", () => {
  for (const [, transformSync] of transforms) {
    const order = [];
    const { code } = transformSync("a; b; c;", {
      plugins: [
        {
          name: "first",
          visitor: {
            Identifier(node, ctx) {
              order.push(`first:${node.name}`);
              if (node.name === "a") node.name = "a1";
              if (node.name === "b") ctx.skip();
              if (node.name === "c") ctx.stop();
            },
          },
        },
        {
          name: "second",
          visitor: {
            Identifier(node) {
              order.push(`second:${node.name}`);
              if (node.name === "a1") node.name = "a2";
            },
          },
        },
        {
          name: "after-stop-stage",
          stage: "beforeCodegen",
          visitor: {
            Identifier(node) {
              order.push(`beforeCodegen:${node.name}`);
            },
          },
        },
      ],
    });
    assert.equal(code, "a2;\nb;\nc;\n");
    assert.deepEqual(order, [
      "first:a",
      "second:a1",
      "first:b",
      "first:c",
      "beforeCodegen:a2",
      "beforeCodegen:b",
      "beforeCodegen:c",
    ]);
  }
});

test("semanticErrors checks input, rechecks afterParse edits, and accepts valid destructuring", () => {
  for (const [, transformSync] of transforms) {
    // Valid destructuring assignments inside functions must NOT report false redeclaration.
    for (const validCode of [
      "let a; function f() { [a] = []; }",
      "let a; function f() { ({ a } = {}); }",
      "let a; const f = () => { ({ a } = {}); };",
      "let a; for ([a] of []);",
      "let a; function f() { [a = (() => { let a = 1; return a; })()] = []; }",
    ]) {
      const result = transformSync(validCode, {
        parser: { semanticErrors: true },
        plugins: [{ name: "noop", visitor: {} }],
      });
      assert.deepEqual(result.diagnostics, []);
    }

    // TypeScript nested namespace passes semantic recheck.
    const ns = transformSync("namespace A.B { export const x = 1; }", {
      filename: "ns.ts",
      parser: { semanticErrors: true },
      plugins: [{ name: "noop", visitor: {} }],
    });
    assert.deepEqual(ns.diagnostics, []);

    // Strict-mode assignment to eval inside destructuring is caught after roundtrip.
    assert.throws(
      () =>
        transformSync('"use strict"; function f() { [eval] = []; }', {
          parser: { semanticErrors: true },
          plugins: [{ name: "noop", visitor: {} }],
        }),
      SyntaxError,
    );

    // Adding "use strict" in afterParse triggers legacy octal literal check.
    assert.throws(
      () =>
        transformSync("var n = 010;", {
          parser: { semanticErrors: true, sourceType: "script" },
          plugins: [
            {
              name: "add-strict",
              visitor: {
                Program(node) {
                  node.body.unshift({
                    type: "ExpressionStatement",
                    expression: { type: "Literal", value: "use strict", raw: '"use strict"' },
                    directive: "use strict",
                  });
                },
              },
            },
          ],
        }),
      SyntaxError,
    );

    // Mutating shared parser options inside a plugin does NOT disable semantic recheck.
    const sharedParser = { semanticErrors: true };
    assert.throws(
      () =>
        transformSync("let x = 1;", {
          parser: sharedParser,
          plugins: [
            {
              name: "dup-and-mutate",
              visitor: {
                Program(node) {
                  node.body.push(structuredClone(node.body[0]));
                  sharedParser.semanticErrors = false;
                },
              },
            },
          ],
        }),
      SyntaxError,
    );
  }
});

test("diagnostics format 1-based line:column and syntax errors throw with plugins", () => {
  for (const [, transformSync] of transforms) {
    assert.throws(
      () =>
        transformSync("a;\nb;\nlet = ;", {
          filename: "broken.js",
          plugins: [{ name: "noop", visitor: {} }],
        }),
      (error) => {
        assert.ok(error instanceof SyntaxError);
        assert.match(error.message, /^broken\.js:3:7:/);
        assert.ok(Array.isArray(error.diagnostics));
        assert.equal(error.diagnostics[0].severity, "error");
        return true;
      },
    );

    assert.throws(
      () =>
        transformSync("// comment\nconst = 1;", {
          plugins: [{ name: "noop", visitor: {} }],
        }),
      SyntaxError,
    );
  }
});

test("transformSync preserves comments across plugin stages", () => {
  for (const [, transformSync] of transforms) {
    const source =
      '/** @license demo */\n// @ts-ignore\nconst chunk = import(/* webpackChunkName: "demo" */ "./demo.js"); // trailing\n';
    const expected = transformSync(source).code;
    for (const stage of ["afterParse", "beforeCodegen"]) {
      const result = transformSync(source, {
        plugins: [{ name: `noop-${stage}`, stage, visitor: {} }],
      });
      assert.deepEqual(result.diagnostics, []);
      assert.equal(result.code, expected);
    }
    const bothStages = transformSync(source, {
      plugins: ["afterParse", "beforeCodegen"].map((stage) => ({
        name: `noop-${stage}`,
        stage,
        visitor: {},
      })),
    });
    assert.equal(bothStages.code, expected);

    const edited = transformSync("/** @license demo */\nconst answer = 1; // keep\n", {
      plugins: [
        {
          name: "rename-with-comments",
          visitor: {
            Identifier(node) {
              if (node.name === "answer") node.name = "renamed";
            },
          },
        },
      ],
    });
    assert.match(edited.code, /\/\*\* @license demo \*\//);
    assert.match(edited.code, /const renamed = 1;/);
    assert.match(edited.code, /\/\/ keep/);

    // comments: "none" still allows pragmas to remain effective across afterParse.
    const pragma = transformSync("/** @jsx h */\nconst el = <div />;", {
      filename: "App.jsx",
      comments: "none",
      transformer: { jsx: { runtime: "classic" } },
      plugins: [{ name: "noop", visitor: {} }],
    });
    assert.match(pragma.code, /h\("div", null\)/);
    assert.doesNotMatch(pragma.code, /@jsx/);
  }
});

test("sourceMap tracks moved Unicode nodes and parameter lists across inserted code", () => {
  for (const [, transformSync] of transforms) {
    const source = 'const 雪 = "🌍";\nconst 星 = 2;\nfunction f(a, b) { return a + b; }';
    const { code, map } = transformSync(source, {
      filename: "unicode.js",
      sourceMap: true,
      generator: { minify: true },
      plugins: [
        {
          name: "reorder-and-insert",
          visitor: {
            Program(node) {
              const [first, second, fn] = node.body;
              node.body = [
                second,
                {
                  type: "ExpressionStatement",
                  expression: { type: "Identifier", name: "injected" },
                },
                first,
                fn,
              ];
            },
          },
        },
      ],
    });

    assert.ok(map);
    assert.equal(map.version, 3);
    assert.deepEqual(map.sources, ["unicode.js"]);
    assert.deepEqual(map.sourcesContent, [source]);

    const segments = decodeSourceMapSegments(map.mappings);
    const secondPos = code.indexOf("const 星");
    const injectedPos = code.indexOf("injected");
    const firstPos = code.indexOf("const 雪");
    const paramOpenPos = code.indexOf("(a,b)");

    assert.ok(injectedPos > secondPos && firstPos > injectedPos);

    const secondSeg = lookupLineCol(segments, 0, secondPos);
    assert.equal(secondSeg?.mapped, true);
    assert.equal(secondSeg?.srcLine, 1);
    assert.equal(secondSeg?.srcCol, 0);

    const firstSeg = lookupLineCol(segments, 0, firstPos);
    assert.equal(firstSeg?.mapped, true);
    assert.equal(firstSeg?.srcLine, 0);
    assert.equal(firstSeg?.srcCol, 0);

    const paramSeg = lookupLineCol(segments, 0, paramOpenPos);
    assert.equal(paramSeg?.mapped, true);
    assert.equal(paramSeg?.srcLine, 2);
    assert.equal(paramSeg?.srcCol, 10);
  }
});

test("JSX text entities, literals in beforeCodegen, nested calls, and error propagation", () => {
  for (const [, transformSync] of transforms) {
    // JSX text entity edit in afterParse.
    const jsx = transformSync("const el = <p>a &amp; b</p>;", {
      filename: "App.jsx",
      plugins: [
        {
          name: "edit-jsx-text",
          visitor: {
            JSXText(node) {
              assert.equal(node.value, "a &amp; b");
              node.value = "x & y";
            },
          },
        },
      ],
    });
    assert.match(jsx.code, /"x & y"/);

    // Literals survive Rust transform -> beforeCodegen decode/encode roundtrip.
    const literals = transformSync('const a = 42n; const b = /foo/gi; const c = `hi ${1}`; const d = 123;', {
      plugins: [{ name: "noop-before-codegen", stage: "beforeCodegen", visitor: {} }],
    });
    assert.equal(
      literals.code,
      'const a = 42n;\nconst b = /foo/gi;\nconst c = `hi ${1}`;\nconst d = 123;\n',
    );

    // Nested transformSync inside a visitor does not corrupt outer source/options.
    const nested = transformSync("const outer = 1;", {
      plugins: [
        {
          name: "nested",
          visitor: {
            Identifier(node) {
              if (node.name === "outer") {
                const inner = transformSync("const inner: number = 2; debugger;", {
                  filename: "inner.ts",
                  plugins: [removeDebuggerPlugin],
                });
                assert.equal(inner.code, "const inner = 2;\n");
                node.name = "outerRenamed";
              }
            },
          },
        },
      ],
    });
    assert.equal(nested.code, "const outerRenamed = 1;\n");

    // Plugin exception propagates with exact original error object.
    const sentinel = new RangeError("custom plugin error");
    assert.throws(
      () =>
        transformSync("const x = 1;", {
          plugins: [
            {
              name: "thrower",
              visitor: {
                Program() {
                  throw sentinel;
                },
              },
            },
          ],
        }),
      (error) => error === sentinel,
    );
  }
});

test("plugin validation, cross-realm objects, inherited options, and browser rejection", () => {
  for (const [, transformSync] of transforms) {
    // Inherited options preserved with empty plugins array.
    const inherited = Object.assign(Object.create({ filename: "input.ts" }), { plugins: [] });
    assert.deepEqual(transformSync("let x: number = 1;", inherited), {
      code: "let x = 1;\n",
      diagnostics: [],
    });

    // Cross-realm plain plugin object is accepted.
    const realmPlugin = vm.runInNewContext('({ name: "realm", visitor: {} })');
    assert.deepEqual(transformSync("const x = 1;", { plugins: [realmPlugin] }), {
      code: "const x = 1;\n",
      diagnostics: [],
    });

    // Invalid plugin definitions throw TypeError.
    assert.throws(() => transformSync("const x = 1;", { plugins: null }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: "bad" }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [, ] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [new Map()] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "", visitor: {} }] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "a", stage: "bad", visitor: {} }] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "a", extra: 1, visitor: {} }] }), TypeError);
  }

  // core-browser calls encodeTransformApiOptions(options) without withPlugins=true, rejecting plugins.
  assert.throws(
    () => encodeTransformApiOptions({ plugins: [{ name: "a", visitor: {} }] }),
    TypeError,
  );
});
