import assert from "node:assert/strict";
import test from "node:test";
import vm from "node:vm";

import { SourceMapConsumer } from "source-map";
import { merge, mergePlugins as mergePluginsCore, transformSync as transformCore } from "@swc-next/core";
import {
  mergePlugins as mergePluginsStandalone,
  transformSync as transformStandalone,
} from "@swc-next/transformer";

const transforms = [
  ["@swc-next/core", transformCore, mergePluginsCore],
  ["@swc-next/transformer", transformStandalone, mergePluginsStandalone],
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

test("transformSync plugins remove debugger and lower TypeScript", () => {
  for (const [, transformSync] of transforms) {
    const result = transformSync("const answer: number = 42; debugger;", {
      filename: "input.ts",
      plugins: [removeDebuggerPlugin],
    });
    assert.deepEqual(result, { code: "const answer = 42;\n" });

    const singleSlot = transformSync("if (ok) debugger;", {
      plugins: [removeDebuggerPlugin],
    });
    assert.deepEqual(singleSlot, { code: "if (ok) ;\n" });
  }
});

test("transformSync runs afterParse, built-in transforms, and beforeCodegen in order", () => {
  for (const [, transformSync] of transforms) {
    const events = [];
    const { code } = transformSync("const x: number = <div />;", {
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

test("same-stage plugins run separate walks in plugin order with isolated controls", () => {
  for (const [, transformSync] of transforms) {
    const order = [];
    const { code } = transformSync("a; b; c; d;", {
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
    assert.equal(code, "a2;\nb;\nc;\nd;\n");
    assert.deepEqual(order, [
      "first:a",
      "first:b",
      "first:c",
      "second:a1",
      "second:b",
      "second:c",
      "second:d",
      "beforeCodegen:a2",
      "beforeCodegen:b",
      "beforeCodegen:c",
      "beforeCodegen:d",
    ]);
  }
});

test("mergePlugins combines non-semantic same-stage plugins into one walk", () => {
  for (const [, transformSync, mergePlugins] of transforms) {
    const order = [];
    const a = {
      name: "first",
      visitor: {
        Identifier(node, ctx) {
          order.push(`first:${node.name}`);
          if (node.name === "a") node.name = "a1";
          if (node.name === "b") ctx.skip();
          if (node.name === "c") ctx.stop();
        },
      },
    };
    const b = {
      name: "second",
      visitor: {
        Identifier(node) {
          order.push(`second:${node.name}`);
          if (node.name === "a1") node.name = "a2";
        },
      },
    };
    const c = {
      name: "third",
      visitor: {
        Identifier(node) {
          order.push(`third:${node.name}`);
        },
      },
    };

    const merged = mergePlugins([a, b]);
    assert.equal(merged.name, "first+second");
    assert.equal(merged.stage, "afterParse");

    const { code } = transformSync("a; b; c; d;", {
      plugins: [merged, c],
    });
    assert.equal(code, "a2;\nb;\nc;\nd;\n");
    assert.deepEqual(order, [
      "first:a",
      "second:a1",
      "first:b",
      "first:c",
      "third:a2",
      "third:b",
      "third:c",
      "third:d",
    ]);

    // Preserves beforeCodegen stage, handles empty arrays, and supports nested merging.
    const before = mergePlugins([
      { name: "bc1", stage: "beforeCodegen", visitor: {} },
      { name: "bc2", stage: "beforeCodegen", visitor: {} },
    ]);
    assert.equal(before.stage, "beforeCodegen");
    assert.equal(before.name, "bc1+bc2");
    assert.equal(transformSync("const x = 1;", { plugins: [mergePlugins([]), before] }).code, "const x = 1;\n");

    const nestedOrder = [];
    const nested = mergePlugins([
      mergePlugins([
        { name: "n1", visitor: { Identifier() { nestedOrder.push("n1"); } } },
        { name: "n2", visitor: { Identifier() { nestedOrder.push("n2"); } } },
      ]),
      { name: "n3", visitor: { Identifier() { nestedOrder.push("n3"); } } },
    ]);
    transformSync("x;", { plugins: [nested] });
    assert.deepEqual(nestedOrder, ["n1", "n2", "n3"]);

    // Rejects semantic plugins, mixed stages, and invalid inputs.
    assert.throws(
      () => mergePlugins([{ name: "sem", semantic: true, visitor: {} }]),
      TypeError,
    );
    assert.throws(
      () =>
        mergePlugins([
          { name: "plain", visitor: {} },
          { name: "sem", semantic: true, visitor: {} },
        ]),
      TypeError,
    );
    assert.throws(
      () =>
        mergePlugins([
          { name: "ap", stage: "afterParse", visitor: {} },
          { name: "bc", stage: "beforeCodegen", visitor: {} },
        ]),
      TypeError,
    );
    assert.throws(() => mergePlugins(null), TypeError);
    assert.throws(() => mergePlugins([,]), TypeError);
    assert.throws(() => mergePlugins([{ name: "", visitor: {} }]), TypeError);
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
      assert.equal(typeof result.code, "string");
    }

    // TypeScript nested namespace passes semantic recheck.
    const ns = transformSync("namespace A.B { export const x = 1; }", {
      filename: "ns.ts",
      parser: { semanticErrors: true },
      plugins: [{ name: "noop", visitor: {} }],
    });
    assert.equal(typeof ns.code, "string");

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

test("sourceMap keeps renamed JSX tags and attributes with hyphens", () => {
  for (const [, transformSync] of transforms) {
    const { code, map } = transformSync('const el = <custom-element data-x="1" />;', {
      filename: "input.jsx",
      sourceMap: true,
      transformer: { jsx: false },
      generator: { minify: true },
      plugins: [
        {
          name: "rename-jsx",
          visitor: {
            JSXIdentifier(node) {
              if (node.name === "custom-element") node.name = "Widget";
              if (node.name === "data-x") node.name = "data-y";
            },
          },
        },
      ],
    });
    assert.equal(code, 'const el=<Widget data-y="1"/>;');
    assert.deepEqual(map.names, ["custom-element", "data-x"]);
  }
});

test("sourceMap tracks moved Unicode nodes and leaves inserted code unmapped", async () => {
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

    await SourceMapConsumer.with(map, null, (consumer) => {
      const positionAt = (text) => {
        const column = code.indexOf(text);
        assert.notEqual(column, -1);
        return consumer.originalPositionFor({ line: 1, column });
      };

      assert.ok(code.indexOf("const 星") < code.indexOf("injected"));
      assert.ok(code.indexOf("injected") < code.indexOf("const 雪"));
      assert.deepEqual(positionAt("const 星"), { source: "unicode.js", line: 2, column: 0, name: null });
      assert.deepEqual(positionAt("injected"), { source: null, line: null, column: null, name: null });
      assert.deepEqual(positionAt("const 雪"), { source: "unicode.js", line: 1, column: 0, name: null });
      assert.deepEqual(positionAt("(a,b)"), { source: "unicode.js", line: 3, column: 10, name: null });
    });
  }
});

test("sourceMap preserves original names when a plugin renames typed bindings", async () => {
  const source = "const value: number = 1;\nexport function f(original?: string) { return original; }\n";
  for (const [, transformSync] of transforms) {
    const { code, map } = transformSync(source, {
      filename: "typed.ts",
      sourceMap: true,
      plugins: [
        {
          name: "rename-typed-bindings",
          visitor: {
            VariableDeclarator(node) {
              if (node.id.type === "Identifier" && node.id.name === "value") {
                node.id = { ...node.id, name: "v" };
              }
            },
            FunctionDeclaration(node) {
              if (node.params[0]?.type === "Identifier" && node.params[0].name === "original") {
                node.params[0] = { ...node.params[0], name: "o" };
              }
            },
          },
        },
      ],
    });

    assert.ok(map);
    const lines = code.split("\n");
    await SourceMapConsumer.with(map, null, (consumer) => {
      const vCol = lines[0].indexOf("const v") + "const ".length;
      const oCol = lines[1].indexOf("function f(o)") + "function f(".length;
      assert.deepEqual(consumer.originalPositionFor({ line: 1, column: vCol }), {
        source: "typed.ts",
        line: 1,
        column: 6,
        name: "value",
      });
      assert.deepEqual(consumer.originalPositionFor({ line: 2, column: oCol }), {
        source: "typed.ts",
        line: 2,
        column: 18,
        name: "original",
      });
    });
  }
});

test("sourceMap preserves typed binding names through beforeCodegen when types are retained", () => {
  const source = "const value: number = 1;";
  const options = { filename: "typed.ts", sourceMap: true, transformer: { typescript: false } };
  const rename = {
    name: "rename",
    visitor: {
      VariableDeclarator(node) {
        node.id.name = "v";
      },
    },
  };
  const noop = { name: "noop", stage: "beforeCodegen", visitor: {} };

  for (const [, transformSync] of transforms) {
    const late = transformSync(source, { ...options, plugins: [{ ...rename, stage: "beforeCodegen" }] });
    assert.equal(late.code, "const v: number = 1;\n");
    assert.deepEqual(late.map.names, ["value"]);

    const both = transformSync(source, { ...options, plugins: [rename, noop] });
    assert.equal(both.code, late.code);
    assert.deepEqual(both.map.names, ["value"]);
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

test("plugin validation, cross-realm objects, and inherited options", () => {
  for (const [, transformSync] of transforms) {
    // Inherited options preserved with empty plugins array.
    const inherited = Object.assign(Object.create({ filename: "input.ts" }), { plugins: [] });
    assert.deepEqual(transformSync("let x: number = 1;", inherited), {
      code: "let x = 1;\n",
    });

    // Cross-realm plain plugin object is accepted.
    const realmPlugin = vm.runInNewContext('({ name: "realm", visitor: {} })');
    assert.deepEqual(transformSync("const x = 1;", { plugins: [realmPlugin] }), {
      code: "const x = 1;\n",
    });

    // Invalid plugin definitions throw TypeError.
    assert.throws(() => transformSync("const x = 1;", { plugins: null }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: "bad" }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [, ] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [new Map()] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "", visitor: {} }] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "a", stage: "bad", visitor: {} }] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "a", semantic: "yes", visitor: {} }] }), TypeError);
    assert.throws(() => transformSync("const x = 1;", { plugins: [{ name: "a", extra: 1, visitor: {} }] }), TypeError);
  }
});

test("a semantic afterParse pass sees renamed bindings and references", () => {
  for (const [, transformSync] of transforms) {
    function checkRename(source, filename, original) {
      const seen = [];
      const { code, map } = transformSync(source, {
        filename,
        sourceMap: true,
        plugins: [
          {
            name: "rename",
            visitor: {
              Identifier(node) {
                if (node.name === original) node.name = "foo";
              },
            },
          },
          {
            name: "inspect",
            semantic: true,
            visitor: {
              Identifier(node, ctx) {
                seen.push(node.name);
                assert.ok(ctx.scope.hasBinding("foo"));
              },
            },
          },
        ],
      });
      assert.deepEqual(seen, ["foo", "foo"]);
      assert.equal(code, "const foo = 1;\nexport default foo;\n");
      assert.deepEqual(map.names, [original]);
    }

    checkRename("const _foo: number = 1; export default _foo;", "input.ts", "_foo");
    checkRename("const _foo = 1; export default _foo;", "input.js", "_foo");
    checkRename("const _foo_: number = 1; export default _foo_;", "input.ts", "_foo_");
  }
});

test("a semantic afterParse pass reads edited literal and JSX text", () => {
  for (const [, transformSync] of transforms) {
    const seen = [];
    transformSync('const el = <p>old{"old"}{`old`}</p>;', {
      filename: "input.tsx",
      plugins: [
        {
          name: "edit",
          visitor: {
            JSXText(node) { node.value = "new"; },
            Literal(node) {
              node.value = "new";
              node.raw = '"new"';
            },
            TemplateElement(node) { node.value = { raw: "new", cooked: "new" }; },
          },
        },
        {
          name: "inspect",
          semantic: true,
          visitor: {
            JSXText(node) { seen.push(node.value); },
            Literal(node) { seen.push(node.value, node.raw); },
            TemplateElement(node) { seen.push(node.value.cooked, node.value.raw); },
          },
        },
      ],
    });
    assert.deepEqual(seen, ["new", "new", '"new"', "new", "new"]);
  }
});

test("semantic plugins run in isolated passes and expose scope and bindingOf only when enabled", () => {
  for (const [, transformSync] of transforms) {
    const events = [];
    const { code } = transformSync(
      "const a: number = 1; let b = 2; b = 3; function f() { return a + b; }",
      {
        filename: "input.ts",
        plugins: [
          {
            name: "plain-1",
            visitor: {
              Program(_node, ctx) {
                events.push(["plain-1:Program", "scope" in ctx, "bindingOf" in ctx]);
              },
              VariableDeclaration(node) {
                if (node.declarations[0]?.id?.name === "a") events.push("plain-1:a");
              },
            },
          },
          {
            name: "plain-2",
            visitor: {
              Program(node, ctx) {
                events.push(["plain-2:Program", "scope" in ctx, "bindingOf" in ctx]);
                node.body.unshift({
                  type: "VariableDeclaration",
                  kind: "const",
                  declarations: [
                    {
                      type: "VariableDeclarator",
                      id: { type: "Identifier", name: "inserted" },
                      init: { type: "Literal", value: 42 },
                    },
                  ],
                });
              },
              VariableDeclaration(node) {
                if (node.declarations[0]?.id?.name === "a") events.push("plain-2:a");
              },
            },
          },
          {
            name: "sem-after-parse",
            semantic: true,
            visitor: {
              Program(_node, ctx) {
                events.push([
                  "sem-after:Program",
                  "scope" in ctx,
                  typeof ctx.bindingOf === "function",
                  "semantic" in ctx,
                ]);
              },
              ReturnStatement(_node, ctx) {
                const a = ctx.scope.getBinding("a");
                const b = ctx.scope.getBinding("b");
                const inserted = ctx.scope.getBinding("inserted");
                events.push([
                  "sem-after:Return",
                  ctx.scope.kind,
                  a?.kind,
                  a?.isConstant,
                  b?.isConstant,
                  inserted?.kind,
                  inserted?.isReferenced,
                ]);
              },
            },
          },
          {
            name: "plain-3",
            visitor: {
              Program(_node, ctx) {
                events.push(["plain-3:Program", "scope" in ctx, "bindingOf" in ctx]);
              },
            },
          },
          {
            name: "sem-before-codegen",
            stage: "beforeCodegen",
            semantic: true,
            visitor: {
              Program(_node, ctx) {
                events.push(["sem-before:Program", ctx.scope.hasBinding("inserted")]);
              },
            },
          },
        ],
      },
    );

    assert.deepEqual(events, [
      ["plain-1:Program", false, false],
      "plain-1:a",
      ["plain-2:Program", false, false],
      "plain-2:a",
      ["sem-after:Program", true, true, false],
      ["sem-after:Return", "function", "const", true, false, "const", false],
      ["plain-3:Program", false, false],
      ["sem-before:Program", true],
    ]);
    assert.match(code, /const inserted = 42;/);
    assert.doesNotMatch(code, /: number/);
  }
});

test("non-semantic plugins following a semantic plugin share its pass with isolated controls", () => {
  for (const [, transformSync] of transforms) {
    let programFromSem1 = null;
    let programFromPlain = null;
    let programFromSem2 = null;
    const events = [];

    const { code } = transformSync("const a = 1; const b = 2;", {
      plugins: [
        {
          name: "sem-1",
          semantic: true,
          visitor: {
            Program(node, ctx) {
              programFromSem1 = node;
              events.push(["sem-1", ctx.scope.hasBinding("a")]);
              node.body.push({
                type: "VariableDeclaration",
                kind: "const",
                declarations: [
                  {
                    type: "VariableDeclarator",
                    id: { type: "Identifier", name: "fromSem1" },
                    init: { type: "Literal", value: 1 },
                  },
                ],
              });
              ctx.stop();
            },
          },
        },
        {
          name: "plain-after-sem",
          visitor: {
            Program(node, ctx) {
              programFromPlain = node;
              events.push(["plain", "scope" in ctx, "bindingOf" in ctx]);
              node.body.push({
                type: "VariableDeclaration",
                kind: "const",
                declarations: [
                  {
                    type: "VariableDeclarator",
                    id: { type: "Identifier", name: "fromPlain" },
                    init: { type: "Literal", value: 2 },
                  },
                ],
              });
            },
          },
        },
        {
          name: "sem-2",
          semantic: true,
          visitor: {
            Program(node, ctx) {
              programFromSem2 = node;
              events.push([
                "sem-2",
                ctx.scope.hasBinding("fromSem1"),
                ctx.scope.hasBinding("fromPlain"),
              ]);
            },
          },
        },
      ],
    });

    assert.strictEqual(programFromPlain, programFromSem1);
    assert.notStrictEqual(programFromSem2, programFromPlain);
    assert.deepEqual(events, [
      ["sem-1", true],
      ["plain", false, false],
      ["sem-2", true, true],
    ]);
    assert.match(code, /const fromSem1 = 1;/);
    assert.match(code, /const fromPlain = 2;/);
  }
});

test("semantic scope, bindingOf, and generateUid across JS and TypeScript", () => {
  for (const [, transformSync] of transforms) {
    const info = {};
    const { code } = transformSync(
      'import { Button } from "antd"; import type { Props } from "antd"; function f(console: Props) { const g = () => arguments; console.log(Button); return g; } console.log(1);',
      {
        filename: "App.tsx",
        plugins: [
          {
            name: "semantic-inspect",
            semantic: true,
            visitor: merge([
              {
                ImportDeclaration(node, ctx) {
                  for (const spec of node.specifiers) {
                    const binding = ctx.bindingOf(spec.local);
                    info[spec.local.name] = {
                      kind: binding?.kind,
                      isValue: binding?.isValue,
                      isType: binding?.isType,
                      isNamespace: binding?.isNamespace,
                      isReferenced: binding?.isReferenced,
                      isConstant: binding?.isConstant,
                      refs: binding?.references.map((r) => [r.isRead, r.isWrite, r.isType]),
                    };
                  }
                },
                FunctionDeclaration(node, ctx) {
                  info.fnOwn = [ctx.scope.hasOwnBinding("console"), ctx.scope.hasOwnBinding("Button")];
                  info.fnChain = [ctx.scope.hasBinding("Button"), ctx.scope.hasBinding("Props")];
                  // Mutating node.name must not corrupt snapshot binding names.
                  node.id = ctx.scope.generateUidIdentifier("@scope/f");
                },
                Identifier(node, ctx) {
                  if (ctx.parent?.type === "FunctionDeclaration" && ctx.key === "id") {
                    info.newFnIdScope = ctx.scope.kind;
                  }
                },
                MemberExpression(node, ctx) {
                  if (node.object.type === "Identifier" && node.object.name === "console") {
                    const binding = ctx.bindingOf(node.object);
                    info[binding ? "localConsole" : "globalConsole"] = {
                      scope: ctx.scope.kind,
                      kind: binding?.kind ?? null,
                      uid: ctx.scope.generateUidIdentifier("Button").name,
                    };
                  }
                },
              },
            ]),
          },
        ],
      },
    );

    assert.deepEqual(info.Button, {
      kind: "import",
      isValue: true,
      isType: true,
      isNamespace: true,
      isReferenced: true,
      isConstant: true,
      refs: [[true, false, false]],
    });
    assert.deepEqual(info.Props, {
      kind: "import",
      isValue: false,
      isType: true,
      isNamespace: true,
      isReferenced: true,
      isConstant: true,
      refs: [[false, false, true]],
    });
    assert.deepEqual(info.fnOwn, [true, false]);
    assert.deepEqual(info.fnChain, [true, false]);
    assert.equal(info.newFnIdScope, "module");
    assert.deepEqual(info.localConsole, { scope: "function", kind: "param", uid: "_Button" });
    assert.deepEqual(info.globalConsole, { scope: "module", kind: null, uid: "_Button2" });
    assert.match(code, /function _scope_f\(/);
  }
});

test("semantic referenceOf, scope.root, and binding.declarations", () => {
  for (const [, transformSync] of transforms) {
    const info = { devRefs: [], helperRefs: [] };
    transformSync(
      'const helper = () => 1; function format(x: string): number; function format(x: any) { return x; } enum E { A } namespace N { export const v = 1; } const obj = { __DEV__: 1 }; function run(a: typeof helper) { return [obj.__DEV__, __DEV__, helper(), format("a"), E.A, N.v, a]; }',
      {
        filename: "mod.ts",
        plugins: [
          {
            name: "query-apis",
            semantic: true,
            visitor: {
              Program(_node, ctx) {
                info.formatDeclCount = ctx.scope.getBinding("format")?.declarations.length;
                info.enumKind = ctx.scope.getBinding("E")?.kind;
                info.nsKind = ctx.scope.getBinding("N")?.kind;
              },
              ReturnStatement(_node, ctx) {
                info.rootSameAsParent = ctx.scope.root === ctx.scope.parent;
                info.rootKind = ctx.scope.root.kind;
              },
              Identifier(node, ctx) {
                if (node.name === "__DEV__") {
                  const ref = ctx.referenceOf(node);
                  info.devRefs.push(ref ? [ref.binding === null, ref.isRead, ref.isWrite, ref.isType] : null);
                } else if (node.name === "helper") {
                  const ref = ctx.referenceOf(node);
                  if (ref) info.helperRefs.push([ref.binding?.name, ref.isType, ref.isRead, ref.space]);
                }
              },
            },
          },
        ],
      },
    );

    assert.equal(info.formatDeclCount, 2);
    assert.equal(info.enumKind, "enum");
    assert.equal(info.nsKind, "namespace");
    assert.equal(info.rootSameAsParent, true);
    assert.equal(info.rootKind, "global");
    // `{ __DEV__: 1 }` -> null, `obj.__DEV__` -> null, `__DEV__` -> global read ref
    assert.deepEqual(info.devRefs, [null, null, [true, true, false, false]]);
    // `typeof helper` -> type-only value-space ref, `helper()` -> runtime value read ref
    assert.deepEqual(info.helperRefs, [
      ["helper", true, false, "value"],
      ["helper", false, true, "value"],
    ]);
  }
});
