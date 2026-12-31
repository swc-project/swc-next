import assert from "node:assert/strict";
import test from "node:test";

import { decode } from "@swc-next/protocol/ast/decode";
import * as core from "@swc-next/core";
import { langFromPath, parseSync, sourceTypeFromPath, transformSync, walk } from "@swc-next/core";
import { parseSync as parseStandalone } from "@swc-next/parser";

test("parser options use strings without enum value exports", () => {
  assert.equal("Lang" in core, false);
  assert.equal("SourceType" in core, false);
  assert.equal("CommentMode" in core, false);
  assert.equal(langFromPath("input.ts"), "ts");
  assert.equal(sourceTypeFromPath("input.cjs"), "commonjs");

  const result = parseSync("// comment\nconst value: number = 1;", {
    lang: "ts",
    sourceType: "script",
    comments: "none",
  });
  assert.equal("meta" in result, false);
  assert.equal(result.program.sourceType, "script");
  assert.deepEqual(result.comments, []);
  assert.equal(result.program.body[0].declarations[0].id.typeAnnotation.type, "TSTypeAnnotation");
});

test("decoder reads little-endian words from unaligned buffers", () => {
  const backing = new ArrayBuffer(81);
  const buffer = new Uint8Array(backing, 1, 80);
  const view = new DataView(backing, 1, 80);
  view.setUint32(0, 1, true); // node count
  view.setUint32(4, 4, true); // extra-data unit count
  view.setUint32(56, 0xffffffff, true); // no hashbang

  const result = decode(buffer, "");
  assert.deepEqual(result.program, {
    type: "Program",
    start: 0,
    end: 0,
    sourceType: "module",
    hashbang: null,
    body: [],
  });
  assert.deepEqual(result.comments, []);
});

test("decoder preserves nested types through the lazy program getter", () => {
  const depth = 600;
  const source = `type Value = string${"[]".repeat(depth)};`;
  const result = parseSync(source, { lang: "ts" });
  const program = result.program;
  let type = program.body[0].typeAnnotation;
  for (let index = 0; index < depth; index++) {
    assert.equal(type.type, "TSArrayType");
    type = type.elementType;
  }
  assert.equal(type.type, "TSStringKeyword");
  assert.equal(result.program, program);

  const tsx = parseSync(source, { lang: "tsx" });
  assert.deepEqual(tsx.program, program);
});

test("decoder rejects unknown diagnostic severities", () => {
  const buffer = new Uint8Array(65);
  const view = new DataView(buffer.buffer);
  view.setUint32(0, 1, true); // node count
  view.setUint32(24, 1, true); // diagnostic count
  buffer[64] = 0xff; // diagnostic severity

  const result = decode(buffer, "");
  assert.throws(
    () => result.diagnostics,
    new RangeError("Unknown diagnostic severity 255"),
  );
});

test("parseSync exposes the program lazily", () => {
  const result = parseSync("const answer = 42;");
  const descriptor = Object.getOwnPropertyDescriptor(result, "program");

  assert.equal(typeof descriptor.get, "function");
  assert.equal(descriptor.set, undefined);
  assert.equal(descriptor.enumerable, true);
  assert.equal(descriptor.configurable, true);

  const program = result.program;
  assert.equal(program.type, "Program");
  assert.equal(program.body[0].type, "VariableDeclaration");
  assert.equal(result.program, program);

  const frozen = Object.freeze(parseSync("/* ok */ const answer = 42;", { comments: "all" }));
  assert.equal(frozen.program, frozen.program);
  assert.equal(frozen.comments.length, 1);
  assert.deepEqual(frozen.diagnostics, []);
});

test("parseSync preserves source-backed lone surrogates", () => {
  for (const lang of ["js", "ts"]) {
    const comments = parseSync("/* 😀 */\n// \ud800", { lang }).comments;
    assert.equal(comments[0].value, " 😀 ");
    assert.equal(comments[1].value, " \ud800");

    const lone = parseSync('"\ud800";', { lang }).program.body[0];
    assert.equal(lone.expression.value, "\ud800");
    assert.equal(lone.directive, "\ud800");

    const loneTemplate = parseSync("tag`\ud800`;", { lang }).program.body[0];
    assert.deepEqual(loneTemplate.expression.quasi.quasis[0].value, { raw: "\ud800", cooked: "\ud800" });
  }
});

test("parseSync preserves lazy source data across buffer reuse", () => {
  const source = '/* 雪😀 */ const 名字 = "🌍";';
  for (const parse of [parseSync, parseStandalone]) {
    for (const lang of ["js", "ts"]) {
      const result = parse(source, { lang, comments: "all" });

      parse(" ".repeat(256), { lang });
      transformSync(" ".repeat(512));

      const declaration = result.program.body[0].declarations[0];
      assert.equal(declaration.id.name, "名字");
      assert.equal(declaration.init.value, "🌍");
      assert.equal(declaration.init.raw, '"🌍"');
      assert.equal(result.comments[0].value, " 雪😀 ");
    }
  }
});

test("decoder preserves lone surrogates in RegExp source", () => {
  for (const lang of ["js", "ts"]) {
    const regexp = parseSync("/\ud800/gi;", { lang }).program.body[0].expression;
    assert.equal(regexp.raw, "/\ud800/gi");
    assert.equal(regexp.regex.pattern, "\ud800");
    assert.equal(regexp.regex.flags, "gi");
  }
});

test("parseSync exposes flat comments lazily", () => {
  const source =
    '#!/usr/bin/env node\nconst emoji = "😀";\n// one 😀\n/* two */';
  const result = parseSync(source, { comments: "all" });
  const descriptor = Object.getOwnPropertyDescriptor(result, "comments");

  assert.equal(typeof descriptor.get, "function");
  assert.equal(descriptor.set, undefined);
  assert.equal(descriptor.enumerable, true);
  assert.equal(descriptor.configurable, true);

  const lineStart = source.indexOf("// one 😀");
  const blockStart = source.indexOf("/* two */");
  assert.deepEqual(result.comments, [
    {
      type: "Line",
      value: " one 😀",
      start: lineStart,
      end: lineStart + "// one 😀".length,
    },
    {
      type: "Block",
      value: " two ",
      start: blockStart,
      end: blockStart + "/* two */".length,
    },
  ]);
  assert.equal(result.comments, result.comments);
});

test("parseSync exposes HTML comments without delimiters", () => {
  const source = "<!-- open\n--> close\n";
  const result = parseSync(source, {
    comments: "all",
    sourceType: "script",
  });

  assert.deepEqual(result.comments, [
    { type: "Line", value: " open", start: 0, end: 9 },
    { type: "Line", value: " close", start: 10, end: 19 },
  ]);
});

test("parseSync defaults to flat comments and returns an empty array", () => {
  const result = parseSync("const answer = 42;");

  assert.deepEqual(result.comments, []);
  assert.equal(result.comments, result.comments);
});

test("parseSync forwards shared comment policies", () => {
  for (const parse of [parseSync, parseStandalone]) {
    const omitted = parse("// omitted", { comments: "none" });
    assert.deepEqual(omitted.comments, []);

    const collected = parse("// collected", { comments: "all" });
    assert.deepEqual(collected.comments.map(comment => comment.value), [" collected"]);
  }
});

test("errorRecovery controls whether diagnostics throw a DiagnosticError", () => {
  for (const parse of [parseSync, parseStandalone]) {
    const source = "const a; const b;";
    const recovered = parse(source, { errorRecovery: true });
    assert.equal(recovered.diagnostics.length, 2);
    assert.ok(recovered.program.body.length > 0);
    for (const options of [undefined, null, {}, { errorRecovery: false }]) {
      assert.throws(() => parse(source, options), (error) => {
        assert.ok(error instanceof SyntaxError);
        assert.deepEqual(error.diagnostics, recovered.diagnostics);
        return true;
      });
    }
    const semantic = "let a; let a;";
    const options = { semanticErrors: true, errorRecovery: true };
    const semanticDiagnostics = parse(semantic, options).diagnostics;
    assert.throws(() => parse(semantic, { semanticErrors: true }), (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.deepEqual(error.diagnostics, semanticDiagnostics);
      return true;
    });
    assert.deepEqual(parse("let a;", { errorRecovery: true }).diagnostics, []);
  }
});

test("parseSync exposes parser diagnostics lazily", () => {
  const result = parseSync("const = 1", { errorRecovery: true });
  const descriptor = Object.getOwnPropertyDescriptor(result, "diagnostics");

  assert.equal(typeof descriptor.get, "function");
  assert.equal(descriptor.set, undefined);
  assert.equal(descriptor.enumerable, true);
  assert.equal(result.diagnostics.length, 1);
  const [error] = result.diagnostics;
  assert.equal(error.severity, "error");
  assert.ok(error.message.length > 0);
  assert.equal(error.start, 6);
  assert.equal(error.end, 7);
  assert.deepEqual(error.labels, []);
  assert.equal(result.diagnostics, result.diagnostics);
  assert.equal(result.program.type, "Program");
});

test("parseSync returns an empty diagnostics array for valid input", () => {
  const result = parseSync("const answer = 42;");

  assert.deepEqual(result.diagnostics, []);
  assert.equal(result.diagnostics, result.diagnostics);

  const empty = parseSync("");
  assert.deepEqual(empty.diagnostics, []);
});

test("parseSync makes semantic early-error checking optional", () => {
  const source = "let value; let value;";
  assert.deepEqual(parseSync(source).diagnostics, []);
  assert.deepEqual(parseSync(source, { semanticErrors: false }).diagnostics, []);

  const checked = parseSync(source, { semanticErrors: true, errorRecovery: true });
  assert.equal(checked.diagnostics.length, 1);
  assert.equal(checked.diagnostics[0].severity, "error");
  assert.equal(checked.program.body.length, 2);
  assert.deepEqual(checked.program, parseSync(source).program);

  const valid = parseSync("let value; { let value; }", { semanticErrors: true, errorRecovery: true });
  assert.deepEqual(valid.diagnostics, []);
  const missingExport = "export { missing };";
  assert.deepEqual(parseSync(missingExport).diagnostics, []);
  assert.equal(parseSync(missingExport, { semanticErrors: true, errorRecovery: true }).diagnostics.length, 1);
  assert.throws(() => parseSync(source, { semanticErrors: 1 }), TypeError);
});

test("semantic checking supports TypeScript through both parser entry points", () => {
  const source = "type Value = string; type Value = number;";
  const options = { lang: "ts", semanticErrors: true, errorRecovery: true };
  const checked = parseSync(source, options);
  assert.deepEqual(parseSync(source, { lang: "ts" }).diagnostics, []);
  assert.deepEqual(parseSync(source, { ...options, semanticErrors: false }).diagnostics, []);
  assert.equal(checked.diagnostics.length, 1);
  assert.equal(checked.diagnostics[0].severity, "error");
  assert.deepEqual(checked.program, parseSync(source, { lang: "ts" }).program);
  assert.deepEqual(parseStandalone(source, options).diagnostics, checked.diagnostics);
  assert.deepEqual(parseStandalone(source, options).program, checked.program);
  assert.deepEqual(parseStandalone(source, { ...options, semanticErrors: false }).diagnostics, []);

  const valid = parseSync("interface Value {} interface Value {}", options);
  assert.deepEqual(valid.diagnostics, []);

  const invalid = "type Value = ;";
  assert.deepEqual(
    parseSync(invalid, options).diagnostics,
    parseSync(invalid, { lang: "ts", errorRecovery: true }).diagnostics,
  );
});

test("semantic diagnostics preserve Unicode offsets and related labels", () => {
  const source = "/* 😀 */ let 文; let 文;";
  const result = parseSync(source, { semanticErrors: true, comments: "none", errorRecovery: true });
  const [error] = result.diagnostics;
  assert.equal(error.start, source.lastIndexOf("文"));
  assert.equal(error.end, source.lastIndexOf("文") + 1);
  assert.ok(error.labels.some((label) => label.start === source.indexOf("文")));
  assert.ok(error.message.includes("文"));
  assert.deepEqual(result.comments, []);
});

test("semantic checking appends diagnostics after parser recovery", () => {
  function checkRecovery(source, lang) {
    const unchecked = parseSync(source, { lang, errorRecovery: true });
    const checked = parseSync(source, { lang, semanticErrors: true, errorRecovery: true });
    assert.equal(unchecked.diagnostics.length, 1);
    assert.equal(checked.diagnostics.length, 2);
    assert.deepEqual(checked.diagnostics.slice(0, 1), unchecked.diagnostics);
    assert.equal(checked.diagnostics[1].severity, "error");
    assert.deepEqual(checked.program, unchecked.program);
    assert.deepEqual(checked.comments, unchecked.comments);
    assert.deepEqual(
      parseStandalone(source, { lang, semanticErrors: true, errorRecovery: true }).diagnostics,
      checked.diagnostics,
    );
  }

  checkRecovery("/* 😀 */ const a; let 文; let 文;", "js");
  checkRecovery("/* 😀 */ const a; type Value = string; type Value = number;", "ts");
});

test("parseSync reports diagnostics with UTF-16 offsets", () => {
  const source = "/* 文😀 */ const = 1";
  const result = parseSync(source, { errorRecovery: true });

  assert.equal(result.diagnostics.length, 1);
  assert.equal(result.diagnostics[0].start, source.indexOf("="));
  assert.equal(result.diagnostics[0].end, source.indexOf("=") + 1);
  assert.equal(result.comments[0].value, " 文😀 ");

  const noComments = parseSync(source, { comments: "none", errorRecovery: true });
  assert.deepEqual(noComments.diagnostics, result.diagnostics);
  assert.deepEqual(noComments.comments, []);

  const eofSource = '"文😀"; const value =';
  const eof = parseSync(eofSource, { errorRecovery: true });
  assert.equal(eof.diagnostics.length, 1);
  assert.equal(eof.diagnostics[0].start, eofSource.length);
  assert.equal(eof.diagnostics[0].end, eofSource.length);
});

test("parseSync preserves diagnostic help, labels, and Unicode messages", () => {
  const source = "/* 😀 */ <开始></结束>";
  const result = parseSync(source, { lang: "jsx", errorRecovery: true });

  assert.equal(result.diagnostics.length, 1);
  const [error] = result.diagnostics;
  assert.equal(error.severity, "error");
  assert.ok(error.message.includes("开始"));
  assert.ok(error.message.includes("结束"));
  assert.ok(error.help.length > 0);
  assert.equal(error.start, source.indexOf("结束"));
  assert.equal(error.end, source.indexOf("结束") + 2);
  assert.equal(error.labels.length, 1);
  assert.ok(error.labels[0].message.length > 0);
  assert.equal(error.labels[0].start, source.indexOf("开始"));
  assert.equal(error.labels[0].end, source.indexOf("开始") + 2);
});

test("parseSync decodes diagnostic arrays and optional metadata", () => {
  const result = parseSync("const a; const b;", { errorRecovery: true });

  assert.equal(result.diagnostics.length, 2);
  assert.equal(result.diagnostics[0].severity, "error");
  assert.equal(result.diagnostics[1].severity, "error");
  assert.ok(result.diagnostics[0].start < result.diagnostics[1].start);

  const ambient = parseSync("declare function f() {}", { lang: "dts", errorRecovery: true });
  assert.equal(ambient.diagnostics.length, 1);
  assert.equal(ambient.diagnostics[0].severity, "error");
  assert.equal(ambient.diagnostics[0].help, undefined);
});

test("parseSync includes trivia in the program range", () => {
  const source = "// 😀\nlet value = 1;\n";
  const trivia = "// 😀";
  for (const parse of [parseSync, parseStandalone]) {
    for (const lang of ["js", "ts"]) {
      const { program } = parse(source, { lang });
      assert.equal(program.start, 0);
      assert.equal(program.end, source.length);
      assert.equal(program.body[0].start, source.indexOf("let"));

      const empty = parse(trivia, { lang }).program;
      assert.deepEqual(empty.body, []);
      assert.equal(empty.start, 0);
      assert.equal(empty.end, trivia.length);
    }
  }
});

test("parseSync preserves source encoding at the API boundary", () => {
  const empty = parseSync("");
  assert.deepEqual(empty.program.body, []);
  assert.equal(empty.program.end, 0);

  const source = 'const 값 = "한글😀";';
  const result = parseSync(source);
  const standalone = parseStandalone(source);
  assert.equal(typeof Object.getOwnPropertyDescriptor(result, "program").get, "function");
  assert.equal(result.program.end, source.length);
  assert.equal(result.program.body[0].declarations[0].init.value, "한글😀");
  assert.deepEqual(standalone.program, result.program);

  const high = parseSync('"\ud800";');
  assert.equal(high.program.body[0].expression.value, "\ud800");
  assert.equal(high.program.end, 4);

  const low = parseSync('"\udc00";');
  assert.equal(low.program.body[0].expression.value, "\udc00");
  assert.equal(low.program.end, 4);

  assert.throws(() => parseSync(undefined), TypeError);
  assert.throws(() => parseSync(123), TypeError);
  assert.throws(() => parseStandalone(null), TypeError);
});

test("path helpers return string enum values through N-API", () => {
  assert.equal(langFromPath("input.js"), "js");
  assert.equal(langFromPath("input.jsx"), "jsx");
  assert.equal(langFromPath("input.ts"), "ts");
  assert.equal(langFromPath("input.tsx"), "tsx");
  assert.equal(langFromPath("input.d.ts"), "dts");
  assert.equal(sourceTypeFromPath("input.cjs"), "commonjs");
  assert.equal(sourceTypeFromPath("input.mjs"), "module");
});

test("path helpers preserve strings across the native boundary", () => {
  assert.equal(langFromPath(""), "js");
  assert.equal(langFromPath("한글😀/input.tsx"), "tsx");
  assert.equal(langFromPath("x\0.ts"), "ts");
  assert.equal(langFromPath("\ud800/input.ts"), "ts");
  assert.equal(sourceTypeFromPath("한글😀/input.cjs"), "commonjs");
  assert.equal(langFromPath("한".repeat(1362) + ".ts"), "ts");
  assert.equal(langFromPath("한글😀/".repeat(1000) + "input.tsx"), "tsx");
  assert.throws(() => langFromPath(123));
  assert.throws(() => sourceTypeFromPath(null));
});

test("parseSync decodes JSX entities for ESTree while preserving raw", () => {
  const jsxTextCases = [
    ["<p> A </p>", " A ", " A "],
    ["<p> A \n B \n C </p>", " A \n B \n C ", " A \n B \n C "],
    ["<p>\r\n A\r\n</p>", "\r\n A\r\n", "\r\n A\r\n"],
    ["<p>A\tB</p>", "A\tB", "A\tB"],
    ["<p>\n &#32;A&#32;\n</p>", "\n  A \n", "\n &#32;A&#32;\n"],
    ["<p> &amp; A </p>", " & A ", " &amp; A "],
    ["<p>A&#9;B</p>", "A\tB", "A&#9;B"],
    ["<p>A&#10;B</p>", "A\nB", "A&#10;B"],
    ["<p>A&#13;B</p>", "A\rB", "A&#13;B"],
    ["<p>&#32;</p>", " ", "&#32;"],
    ["<p>&amp;#x20;</p>", "&#x20;", "&amp;#x20;"],
  ];

  for (const lang of ["jsx", "tsx"]) {
    for (const [source, value, raw] of jsxTextCases) {
      const node = parseSync(source, { lang }).program.body[0].expression.children[0];
      assert.equal(node.type, "JSXText");
      assert.equal(node.value, value);
      assert.equal(node.raw, raw);
    }

    const afterBr = parseSync("<p><br />&#32;\n B\n</p>", { lang }).program.body[0].expression.children[1];
    assert.equal(afterBr.type, "JSXText");
    assert.equal(afterBr.value, " \n B\n");
    assert.equal(afterBr.raw, "&#32;\n B\n");

    const attrNewline = parseSync('<p title="A&#10;B" />', { lang }).program.body[0].expression.openingElement.attributes[0].value;
    assert.equal(attrNewline.type, "Literal");
    assert.equal(attrNewline.value, "A\nB");
    assert.equal(attrNewline.raw, '"A&#10;B"');

    const attrEscaped = parseSync('<p title="&amp;#x20;" />', { lang }).program.body[0].expression.openingElement.attributes[0].value;
    assert.equal(attrEscaped.type, "Literal");
    assert.equal(attrEscaped.value, "&#x20;");
    assert.equal(attrEscaped.raw, '"&amp;#x20;"');

    const jsString = parseSync('const s = "A&#10;B &amp;";', { lang }).program.body[0].declarations[0].init;
    assert.equal(jsString.value, "A&#10;B &amp;");
    assert.equal(jsString.raw, '"A&#10;B &amp;"');
  }
});

test("parseSync semantic option returns a read-only semantic snapshot", () => {
  const plain = parseSync("const x = 1;");
  assert.equal("semantic" in plain, false);

  const disabled = parseSync("const x = 1;", { semantic: false });
  assert.equal("semantic" in disabled, false);

  assert.throws(
    () => parseSync("const x = 1;", { semantic: "yes" }),
    new TypeError("semantic must be a boolean"),
  );

  const source = "const a = 1; function f(b) { return a + b + globalVar; }";
  for (const parse of [parseSync, parseStandalone]) {
    const result = parse(source, { semantic: true });
    const { semantic } = result;

    // Accessing semantic before program still hydrates AST node links.
    assert.equal(semantic.rootScope.kind, "module");
    assert.equal(semantic.rootScope.parent, null);
    assert.equal(semantic.rootScope.node, result.program);
    assert.equal(semantic.scopeOf(result.program), semantic.rootScope);

    const fnDecl = result.program.body[1];
    const fnScope = semantic.scopeOf(fnDecl);
    assert.equal(fnScope?.kind, "function");
    assert.equal(fnScope?.parent, semantic.rootScope);
    assert.equal(semantic.scopeOf(result.program.body[0]), null);

    const bindingA = semantic.rootScope.getOwnBinding("a");
    assert.equal(bindingA?.kind, "const");
    assert.equal(bindingA?.isConstant, true);
    assert.equal(bindingA?.references.length, 1);

    const retExpr = fnDecl.body.body[0].argument;
    const refA = retExpr.left.left;
    const refB = retExpr.left.right;
    const refGlobal = retExpr.right;

    assert.equal(semantic.bindingOf(refA), bindingA);
    assert.equal(semantic.referenceOf(refA)?.binding, bindingA);
    assert.equal(semantic.bindingOf(refB), fnScope.getOwnBinding("b"));
    assert.equal(semantic.bindingOf(refGlobal), null);
    assert.equal(semantic.referenceOf(refGlobal)?.binding, null);

    assert.equal(semantic.scopes, semantic.scopes);
    assert.equal(semantic.bindings, semantic.bindings);
    assert.equal(semantic.references, semantic.references);
    assert.deepEqual(
      semantic.bindings.map((b) => b.name),
      ["a", "f", "b"],
    );
    assert.equal(semantic.references.length, 3);
    assert.deepEqual(
      semantic.references.filter((r) => r.binding === null).map((r) => r.node?.name),
      ["globalVar"],
    );
  }
});

test("parseSync semantic option combines with semanticErrors, errorRecovery, and TypeScript", () => {
  const dupSource = "let x = 1; let x = 2;";
  assert.throws(() => parseSync(dupSource, { semantic: true, semanticErrors: true }), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.ok(Array.isArray(error.diagnostics) && error.diagnostics.length > 0);
    return true;
  });

  const recoveredSemantic = parseSync(dupSource, {
    semantic: true,
    semanticErrors: true,
    errorRecovery: true,
  });
  assert.ok(recoveredSemantic.diagnostics.length > 0);
  assert.equal(recoveredSemantic.semantic.rootScope.hasOwnBinding("x"), true);

  const syntaxErrSource = "const x = 1; const y;";
  assert.throws(() => parseSync(syntaxErrSource, { semantic: true }), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.ok(Array.isArray(error.diagnostics) && error.diagnostics.length > 0);
    return true;
  });

  const recoveredSyntax = parseSync(syntaxErrSource, {
    semantic: true,
    errorRecovery: true,
  });
  assert.ok(recoveredSyntax.diagnostics.length > 0);
  assert.equal(recoveredSyntax.semantic.rootScope.hasOwnBinding("x"), true);

  const tsResult = parseSync("type Foo = number; const v: Foo = 1;", {
    lang: "ts",
    semantic: true,
  });
  const typeBinding = tsResult.semantic.bindings.find((b) => b.name === "Foo");
  assert.equal(typeBinding?.isType, true);
  assert.equal(typeBinding?.isValue, false);
  assert.equal(typeBinding?.references.length, 1);
  assert.equal(typeBinding?.references[0].isType, true);

  for (const parse of [parseSync, parseStandalone]) {
    const { program, semantic } = parse("const a = 1; export { a };", { semantic: true });
    const { local, exported } = program.body[1].specifiers[0];
    const binding = semantic.rootScope.getOwnBinding("a");

    assert.notEqual(local, exported);
    assert.equal(semantic.bindingOf(local), binding);
    assert.equal(semantic.referenceOf(local)?.binding, binding);
    assert.equal(binding?.references[0].node, local);
    assert.equal(semantic.bindingOf(exported), null);
    assert.equal(semantic.referenceOf(exported), null);
  }

  const tsExport = parseSync("type T = 1; export type { T };", {
    lang: "ts",
    semantic: true,
  });
  const tsSpec = tsExport.program.body[1].specifiers[0];
  const tsBinding = tsExport.semantic.bindings.find((b) => b.name === "T");
  assert.notEqual(tsSpec.local, tsSpec.exported);
  assert.equal(tsExport.semantic.bindingOf(tsSpec.local), tsBinding);
  assert.equal(tsExport.semantic.referenceOf(tsSpec.local)?.binding, tsBinding);
  assert.equal(tsBinding?.references[0].node, tsSpec.local);
  assert.equal(tsExport.semantic.bindingOf(tsSpec.exported), null);
  assert.equal(tsExport.semantic.referenceOf(tsSpec.exported), null);

  for (const parse of [parseSync, parseStandalone]) {
    const shadowed = parse("namespace N.M { export const x = 1; }\nconst M = 2;\nconsole.log(M);", {
      lang: "ts",
      sourceType: "module",
      semantic: true,
    });
    const { rootScope } = shadowed.semantic;
    const blockScope = shadowed.semantic.scopeOf(shadowed.program.body[0].body);
    const use = shadowed.program.body[2].expression.arguments[0];
    assert.deepEqual([...rootScope.bindings.keys()], ["N", "M"]);
    assert.equal(rootScope.getOwnBinding("M")?.kind, "const");
    assert.equal(rootScope.getBinding("M")?.kind, "const");
    assert.equal(shadowed.semantic.bindingOf(use)?.kind, "const");
    assert.equal(blockScope?.getOwnBinding("M"), null);
    assert.equal(blockScope?.getBinding("M")?.kind, "namespace");
    assert.equal(blockScope?.getBinding("N")?.kind, "namespace");

    const plain = parse("namespace N.M { export const x = 1; }\nconsole.log(M);", {
      lang: "ts",
      sourceType: "module",
      semantic: true,
    });
    const plainBlock = plain.semantic.scopeOf(plain.program.body[0].body);
    const plainUse = plain.program.body[1].expression.arguments[0];
    assert.deepEqual([...plain.semantic.rootScope.bindings.keys()], ["N"]);
    assert.equal(plain.semantic.rootScope.getOwnBinding("M"), null);
    assert.equal(plain.semantic.rootScope.getBinding("M"), null);
    assert.equal(plain.semantic.bindingOf(plainUse), null);
    assert.equal(plainBlock?.getOwnBinding("M"), null);
    assert.equal(plainBlock?.getBinding("M")?.kind, "namespace");

    const innerShadow = parse("namespace N.M { const M = 1; function f() { return M; } }", {
      lang: "ts",
      sourceType: "module",
      semantic: true,
    });
    const innerBlock = innerShadow.semantic.scopeOf(innerShadow.program.body[0].body);
    const innerFn = innerShadow.semantic.scopeOf(innerShadow.program.body[0].body.body[1]);
    assert.equal(innerBlock?.getOwnBinding("M")?.kind, "const");
    assert.equal(innerBlock?.getBinding("M")?.kind, "const");
    assert.equal(innerFn?.getBinding("M")?.kind, "const");

    const deep = parse("namespace N.M.K { function f() { return M; } }", {
      lang: "ts",
      sourceType: "module",
      semantic: true,
    });
    const deepBlock = deep.semantic.scopeOf(deep.program.body[0].body);
    const deepFn = deep.semantic.scopeOf(deep.program.body[0].body.body[0]);
    assert.deepEqual([...deep.semantic.rootScope.bindings.keys()], ["N"]);
    assert.equal(deep.semantic.rootScope.getBinding("M"), null);
    assert.equal(deep.semantic.rootScope.getBinding("K"), null);
    assert.equal(deepBlock?.getBinding("K")?.kind, "namespace");
    assert.equal(deepBlock?.getBinding("M")?.kind, "namespace");
    assert.equal(deepFn?.getBinding("M")?.kind, "namespace");
    assert.equal(deepFn?.getBinding("K")?.kind, "namespace");
  }
});

test("parseSync semantic parentOf matches ESTree parents without mutating enumerable keys", () => {
  const cases = [
    {
      lang: "js",
      source: [
        "import { foo } from 'mod';",
        "const a = foo(1, 2);",
        "function fn(x, y = a, { z } = {}) { return [x, y, z]; }",
        "export { a };",
      ].join("\n"),
    },
    {
      lang: "tsx",
      source: [
        "import type { Foo } from 'mod';",
        "interface Dict { [key: string]: number }",
        "const typed: number = 1;",
        "function fn(this: Dict, a?: string, @dec b: number = typed, { c }: { c: Foo } = { c: 1 } as any) {",
        "  try { return <div data-id={b}>{a}{c}</div>; } catch (err: unknown) { return err; }",
        "}",
        "class Box { constructor(@dec public x: number = 1, @dec readonly y?: string) {} }",
      ].join("\n"),
    },
  ];

  for (const parse of [parseSync, parseStandalone]) {
    for (const { lang, source } of cases) {
      const { program, semantic } = parse(source, { lang, sourceType: "module", semantic: true });

      assert.equal(semantic.parentOf(program), null);
      assert.doesNotThrow(() => JSON.stringify(program));
      assert.equal(Object.keys(program).includes("parent"), false);

      let visited = 0;
      walk(program, {
        enter(node, ctx) {
          visited++;
          assert.equal(
            semantic.parentOf(node),
            ctx.parent,
            `${lang}: parent mismatch for ${node.type} (${node.start}..${node.end}) at key ${String(ctx.key)}`,
          );
        },
      });
      assert.ok(visited > 20);
    }
  }

  const first = parseSync("const a = 1;", { semantic: true });
  const second = parseSync("const b = 2;", { semantic: true });
  assert.equal(first.semantic.parentOf(second.program.body[0]), null);
  assert.equal(first.semantic.parentOf({ type: "Identifier", name: "x" }), null);
  assert.equal(first.semantic.parentOf(null), null);

  // TSIndexSignatureParameter passes through f_name without clobbering its binding.
  const idx = parseSync("interface Dict { [k: string]: number }", { lang: "ts", semantic: true });
  const sig = idx.program.body[0].body.body[0];
  const param = sig.parameters[0];
  assert.equal(idx.semantic.parentOf(param), sig);
  assert.equal(idx.semantic.parentOf(param.typeAnnotation), param);

  // Mutating node spans does not break parentOf, bindingOf, or referenceOf.
  const mutated = parseSync("const a = 1; console.log(a);", { semantic: true });
  const callArg = mutated.program.body[1].expression.arguments[0];
  callArg.start = 0;
  callArg.end = 0;
  assert.equal(mutated.semantic.parentOf(callArg), mutated.program.body[1].expression);
  assert.equal(mutated.semantic.bindingOf(callArg), mutated.semantic.rootScope.getOwnBinding("a"));
  assert.equal(mutated.semantic.referenceOf(callArg)?.node, callArg);

  // Non-semantic parses leave AST objects untouched without internal symbols.
  const plain = parseSync("const a = 1;");
  assert.deepEqual(Object.getOwnPropertySymbols(plain.program), []);
});

test("parseSync semantic reference.space and isType are orthogonal across value, type, namespace, and any", () => {
  const source = [
    "const Shape = 1; type Shape = string; namespace Shape { export type Point = 1 }",
    "f(Shape);",
    "let a: Shape;",
    "let b: Shape.Point;",
    "let c: typeof Shape;",
    "export { Shape };",
    "export type { Shape as ShapeType };",
    "namespace N { export const M = 1; }",
    "import A = N.M;",
    "import type B = N.M;",
  ].join("\n");

  for (const parse of [parseSync, parseStandalone]) {
    const { semantic } = parse(source, { lang: "ts", sourceType: "module", semantic: true });
    const shape = semantic.bindings.find((b) => b.name === "Shape");

    assert.deepEqual(
      shape?.references.map((r) => [r.space, r.isRead, r.isWrite, r.isType]),
      [
        ["value", true, false, false],
        ["type", false, false, true],
        ["namespace", false, false, true],
        ["value", false, false, true],
        ["any", true, false, false],
        ["any", false, false, true],
      ],
    );

    const ns = semantic.bindings.find((b) => b.name === "N");
    assert.deepEqual(
      ns?.references.map((r) => [r.space, r.isRead, r.isWrite, r.isType]),
      [
        ["namespace", true, false, false],
        ["namespace", false, false, true],
      ],
    );

    const del = parse("var x = 1; delete x;", { lang: "js", sourceType: "script", semantic: true });
    const delRef = del.semantic.rootScope.getOwnBinding("x")?.references[0];
    assert.deepEqual(
      [delRef?.space, delRef?.isRead, delRef?.isWrite, delRef?.isType],
      ["value", false, false, false],
    );
  }
});

test("parseSync semantic binding.kind and space flags stay orthogonal", () => {
  const source = [
    'import a, { type b } from "mod";',
    "type T = string;",
    "namespace TypeNs { export type P = 1; }",
    "namespace ValueNs { export const v = 1; }",
    "const Merged = 1; namespace Merged { export type P = 1; }",
    "declare const Env: string;",
    "class Cls {}",
    "enum En { A }",
  ].join("\n");

  for (const parse of [parseSync, parseStandalone]) {
    const { semantic } = parse(source, { lang: "ts", sourceType: "module", semantic: true });
    const summary = (name) => {
      const b = semantic.bindings.find((entry) => entry.name === name);
      return [b?.kind, b?.isValue, b?.isType, b?.isNamespace];
    };

    assert.deepEqual(summary("a"), ["import", true, true, true]);
    assert.deepEqual(summary("b"), ["import", false, true, true]);
    assert.deepEqual(summary("T"), ["type", false, true, false]);
    assert.deepEqual(summary("TypeNs"), ["namespace", false, false, true]);
    assert.deepEqual(summary("ValueNs"), ["namespace", true, false, true]);
    assert.deepEqual(summary("Merged"), ["const", true, false, true]);
    assert.deepEqual(summary("Env"), ["const", true, false, false]);
    assert.deepEqual(summary("Cls"), ["class", true, true, false]);
    assert.deepEqual(summary("En"), ["enum", true, true, true]);
  }
});

test("parseSync semantic captures enum member binding names", () => {
  const source = 'enum E { A = 1, B = A, "foo-bar" = 2, ["baz"] = 3, [`tpl`] = 4, "" = 5 }';

  for (const parse of [parseSync, parseStandalone]) {
    const { program, semantic } = parse(source, { lang: "ts", sourceType: "module", semantic: true });
    const enumDecl = program.body[0];
    const members = enumDecl.body.members;

    assert.deepEqual(
      members.map((member) => semantic.bindingOf(member)?.name),
      ["A", "B", "foo-bar", "baz", "tpl", ""],
    );

    const refA = semantic.referenceOf(members[1].initializer);
    assert.equal(refA?.binding, semantic.bindingOf(members[0]));
    assert.equal(refA?.binding?.name, "A");

    const enumScope = semantic.scopeOf(enumDecl.body);
    assert.equal(enumScope?.getOwnBinding("A"), semantic.bindingOf(members[0]));
    assert.equal(enumScope?.getOwnBinding("B"), semantic.bindingOf(members[1]));
    assert.equal(enumScope?.getOwnBinding("foo-bar"), semantic.bindingOf(members[2]));
    assert.equal(enumScope?.getOwnBinding(""), semantic.bindingOf(members[5]));
    assert.equal(enumScope?.hasOwnBinding(""), true);

    // Mutating member.id.name must not change the captured snapshot binding name.
    members[0].id.name = "Renamed";
    assert.equal(semantic.bindingOf(members[0])?.name, "A");
  }
});

test("parseSync semantic reference.declarations disambiguates merged declarations by space", () => {
  const source = [
    "const Shape = 1; type Shape = string; namespace Shape { export type Point = 1; }",
    "f(Shape);",
    "let a: Shape;",
    "let b: Shape.Point;",
    "let c: typeof Shape;",
    "export { Shape };",
    "export type { Shape as ShapeType };",
    "namespace N { export const x = 1; } namespace N { export type T = 1; }",
    "f(N);",
    "let t: N.T;",
    "class C {} interface C {}",
    "new C();",
    "let ci: C;",
    "function ov(x: string): void; function ov(x: unknown) {}",
    'ov("a");',
    'import type { Foo } from "x";',
    "type TFoo = typeof Foo;",
    "namespace M { export const v = 1; }",
    "import Alias = M.v;",
    "import type TypeAlias = M.v;",
    "f(Alias);",
    "type U = typeof TypeAlias;",
    "const single = 1;",
    "f(single);",
  ].join("\n");

  for (const parse of [parseSync, parseStandalone]) {
    const { semantic } = parse(source, { lang: "ts", sourceType: "module", semantic: true });
    const byName = (name) => semantic.bindings.find((b) => b.name === name);

    const shape = byName("Shape");
    assert.equal(shape?.declarations.length, 3);
    assert.deepEqual(
      shape?.references.map((r) => r.declarations),
      [
        [shape.declarations[0]],
        [shape.declarations[1]],
        [shape.declarations[2]],
        [shape.declarations[0]],
        shape.declarations,
        shape.declarations,
      ],
    );
    assert.strictEqual(shape.references[4].declarations, shape.declarations);
    assert.strictEqual(shape.references[5].declarations, shape.declarations);

    const ns = byName("N");
    assert.equal(ns?.declarations.length, 2);
    assert.deepEqual(
      ns?.references.map((r) => r.declarations),
      [[ns.declarations[0]], ns.declarations],
    );

    const cls = byName("C");
    assert.equal(cls?.declarations.length, 2);
    assert.deepEqual(
      cls?.references.map((r) => r.declarations),
      [[cls.declarations[0]], cls.declarations],
    );

    const ov = byName("ov");
    assert.equal(ov?.declarations.length, 2);
    assert.deepEqual(ov?.references[0].declarations, ov.declarations);

    const foo = byName("Foo");
    assert.deepEqual(foo?.references[0].declarations, foo?.declarations);

    const alias = byName("Alias");
    assert.deepEqual(alias?.references[0].declarations, alias?.declarations);

    const typeAlias = byName("TypeAlias");
    assert.deepEqual(typeAlias?.references[0].declarations, typeAlias?.declarations);

    const single = byName("single");
    assert.strictEqual(single?.references[0].declarations, single?.declarations);

    const unresolvedRef = semantic.references.find((r) => r.binding === null);
    assert.ok(unresolvedRef);
    assert.deepEqual(unresolvedRef.declarations, []);
    assert.equal(Object.isFrozen(unresolvedRef.declarations), true);
  }
});

test("parseSync semantic declarationOf returns per-declaration metadata", () => {
  const source = [
    "const Shape = 1; type Shape = string; namespace Shape { export type Point = 1; }",
    "declare const Config: any; type Config = any;",
    "declare var y: number; var y = 1;",
    "function ov(x: string): void; function ov(x: unknown) {}",
    "declare namespace AmbNs { export const k: number; }",
    "declare enum AmbEn { AmbMember = 1 }",
    "declare global { const g: number; }",
    'import a, { type b } from "mod";',
    "namespace M { export const v = 1; }",
    "import Alias = M.v;",
    "import type TypeAlias = M.v;",
    "class Cls {}",
    "enum En { A }",
    "function fn(p: number) { try {} catch (err) {} }",
    "f(Shape);",
  ].join("\n");

  for (const parse of [parseSync, parseStandalone]) {
    const { program, semantic } = parse(source, {
      lang: "ts",
      sourceType: "module",
      semantic: true,
    });
    const byName = (name) => semantic.bindings.find((b) => b.name === name);
    const declsOf = (name) =>
      byName(name)?.declarations.map((node) => {
        const decl = semantic.declarationOf(node);
        assert.ok(decl);
        assert.strictEqual(decl.node, node);
        assert.strictEqual(semantic.declarationOf(node), decl);
        return [decl.kind, decl.isValue, decl.isType, decl.isNamespace, decl.isAmbient];
      });

    assert.deepEqual(declsOf("Shape"), [
      ["const", true, false, false, false],
      ["type", false, true, false, false],
      ["namespace", false, false, true, false],
    ]);
    assert.deepEqual(declsOf("Config"), [
      ["const", true, false, false, true],
      ["type", false, true, false, false],
    ]);
    assert.deepEqual(declsOf("y"), [
      ["var", true, false, false, true],
      ["var", true, false, false, false],
    ]);
    assert.deepEqual(declsOf("ov"), [
      ["function", true, false, false, true],
      ["function", true, false, false, false],
    ]);
    assert.deepEqual(declsOf("AmbNs"), [["namespace", true, false, true, true]]);
    assert.deepEqual(declsOf("AmbEn"), [["enum", true, true, true, true]]);
    assert.deepEqual(declsOf("AmbMember"), [["enum", true, true, false, true]]);
    assert.deepEqual(declsOf("k"), [["const", true, false, false, true]]);
    assert.deepEqual(declsOf("g"), [["const", true, false, false, true]]);
    assert.deepEqual(declsOf("a"), [["import", true, true, true, false]]);
    assert.deepEqual(declsOf("b"), [["import", false, true, true, false]]);
    assert.deepEqual(declsOf("M"), [["namespace", true, false, true, false]]);
    assert.deepEqual(declsOf("Alias"), [["import", true, false, false, false]]);
    assert.deepEqual(declsOf("TypeAlias"), [["import", false, false, false, false]]);
    assert.deepEqual(declsOf("Cls"), [["class", true, true, false, false]]);
    assert.deepEqual(declsOf("En"), [["enum", true, true, true, false]]);
    assert.deepEqual(declsOf("A"), [["enum", true, true, false, false]]);
    assert.deepEqual(declsOf("p"), [["param", true, false, false, false]]);
    assert.deepEqual(declsOf("err"), [["catch", true, false, false, false]]);

    // Non-declaration nodes return null.
    const refNode = byName("Shape")?.references[0].node;
    assert.equal(semantic.declarationOf(refNode), null);
    assert.equal(semantic.declarationOf(program), null);
    assert.equal(semantic.declarationOf(null), null);
    assert.equal(semantic.declarationOf({ type: "Identifier", name: "x" }), null);

    // Ambient .d.ts declarations all carry isAmbient: true.
    const dts = parse("export const dx: number; export function df(): void; export type DT = string;", {
      lang: "dts",
      sourceType: "module",
      semantic: true,
    });
    const dtsDecl = (name) => {
      const node = dts.semantic.bindings.find((b) => b.name === name)?.declarations[0];
      const decl = dts.semantic.declarationOf(node);
      return [decl?.kind, decl?.isValue, decl?.isType, decl?.isNamespace, decl?.isAmbient];
    };
    assert.deepEqual(dtsDecl("dx"), ["const", true, false, false, true]);
    assert.deepEqual(dtsDecl("df"), ["function", true, false, false, true]);
    assert.deepEqual(dtsDecl("DT"), ["type", false, true, false, true]);
    assert.equal(semantic.declarationOf(dts.semantic.bindings[0].declarations[0]), null);
  }
});

test("parseSync module exposes AST nodes for imports, exports, dynamicImports, and importMetas", () => {
  const source = [
    'import "side-effect";',
    'import def, { a, b as c, type T } from "./dep";',
    'import * as ns from "./ns";',
    "const helper = 1;",
    "export const x = 1;",
    "export function fn() { return import('./dyn-a'); }",
    "export function fn2(p: string) { return [import(`./dyn-b`), import(p), import.meta.url]; }",
    "export class Cls { m() { return new.target; } }",
    "export { helper };",
    "export {};",
    'export { p, q as r } from "./re";',
    'export * from "./star";',
    'export * as allNs from "./all-ns";',
    "export default function defaultFn() {}",
  ].join("\n");

  for (const parse of [parseSync, parseStandalone]) {
    // Reading `module` before `program` decodes once and shares exact AST nodes.
    const parsed = parse(source, { lang: "ts", sourceType: "module" });
    const mod = parsed.module;
    assert.strictEqual(parsed.module, mod);
    assert.equal(mod.hasModuleSyntax, true);

    assert.equal(mod.imports.length, 3);
    assert.strictEqual(mod.imports[0], parsed.program.body[0]);
    assert.strictEqual(mod.imports[1], parsed.program.body[1]);
    assert.strictEqual(mod.imports[2], parsed.program.body[2]);
    assert.deepEqual(
      mod.imports.map((node) => node.source.value),
      ["side-effect", "./dep", "./ns"],
    );

    assert.equal(mod.exports.length, 10);
    assert.deepEqual(
      mod.exports.map((node) => node.type),
      [
        "ExportNamedDeclaration",
        "ExportNamedDeclaration",
        "ExportNamedDeclaration",
        "ExportNamedDeclaration",
        "ExportNamedDeclaration",
        "ExportNamedDeclaration",
        "ExportNamedDeclaration",
        "ExportAllDeclaration",
        "ExportAllDeclaration",
        "ExportDefaultDeclaration",
      ],
    );
    for (let i = 0; i < mod.exports.length; i++) {
      assert.strictEqual(mod.exports[i], parsed.program.body[i + 4]);
    }

    assert.equal(mod.dynamicImports.length, 3);
    assert.deepEqual(
      mod.dynamicImports.map((node) => [node.type, node.source.type]),
      [
        ["ImportExpression", "Literal"],
        ["ImportExpression", "TemplateLiteral"],
        ["ImportExpression", "Identifier"],
      ],
    );
    assert.equal(mod.importMetas.length, 1);
    assert.equal(mod.importMetas[0].type, "MetaProperty");
    assert.equal(mod.importMetas[0].meta.name, "import");
    assert.equal(mod.importMetas[0].property.name, "meta");
  }
});

test("parseSync module distinguishes hasModuleSyntax and links AST nodes with semantic", () => {
  for (const parse of [parseSync, parseStandalone]) {
    // Dynamic import alone does not make a file ESM.
    const dynOnly = parse('function load() { return import("./a"); }', {
      lang: "js",
      sourceType: "script",
    });
    assert.equal(dynOnly.module.hasModuleSyntax, false);
    assert.deepEqual(dynOnly.module.imports, []);
    assert.deepEqual(dynOnly.module.exports, []);
    assert.equal(dynOnly.module.dynamicImports.length, 1);
    assert.equal(dynOnly.module.dynamicImports[0].source.value, "./a");

    // `import.meta` alone counts as module syntax; `new.target` does not.
    const metaOnly = parse("console.log(import.meta.url);", { lang: "js", sourceType: "module" });
    assert.equal(metaOnly.module.hasModuleSyntax, true);
    assert.equal(metaOnly.module.importMetas.length, 1);

    const newTargetOnly = parse("function F() { return new.target; }", {
      lang: "js",
      sourceType: "script",
    });
    assert.equal(newTargetOnly.module.hasModuleSyntax, false);
    assert.deepEqual(newTargetOnly.module.importMetas, []);

    // `export {}` still marks the file as having module syntax.
    const emptyExport = parse("export {};", { lang: "js", sourceType: "module" });
    assert.equal(emptyExport.module.hasModuleSyntax, true);
    assert.equal(emptyExport.module.exports.length, 1);

    // Nested dynamic imports preserve source order (outer before inner).
    const nestedDyn = parse(
      'import(import("./inner"));\nimport("./outer", { with: import("./opt") });',
      { lang: "js", sourceType: "module" },
    );
    assert.equal(nestedDyn.module.dynamicImports.length, 4);
    assert.deepEqual(
      nestedDyn.module.dynamicImports.map((node) => node.source.type),
      ["ImportExpression", "Literal", "Literal", "Literal"],
    );
    assert.equal(nestedDyn.module.dynamicImports[1].source.value, "./inner");
    assert.equal(nestedDyn.module.dynamicImports[2].source.value, "./outer");
    assert.equal(nestedDyn.module.dynamicImports[3].source.value, "./opt");
    for (let i = 1; i < nestedDyn.module.dynamicImports.length; i++) {
      assert.ok(
        nestedDyn.module.dynamicImports[i - 1].start < nestedDyn.module.dynamicImports[i].start,
      );
    }

    // Works seamlessly with `semantic: true` in O(1) via shared AST nodes.
    const withSem = parse(
      'import { createFn as fn } from "pkg";\nconst v = fn(() => import("./x"));\nexport { v };',
      { lang: "ts", sourceType: "module", semantic: true },
    );
    const impSpec = withSem.module.imports[0].specifiers[0];
    const impBinding = withSem.semantic.bindingOf(impSpec.local);
    assert.ok(impBinding);
    assert.equal(impBinding.name, "fn");
    assert.equal(impBinding.references.length, 1);

    const expSpec = withSem.module.exports[0].specifiers[0];
    assert.equal(withSem.semantic.bindingOf(expSpec.local)?.name, "v");
    assert.equal(
      withSem.semantic.parentOf(withSem.module.dynamicImports[0])?.type,
      "ArrowFunctionExpression",
    );
  }
});
