import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import * as json from "@swc-next/formatter-prettier-plugin/json";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";

function format(source, options) {
  return prettier.format(source, { plugins: [json], ...options });
}

test("selects JSON and JSONC independently by path or parser", async () => {
  const source = '// header\n{\n"key":"😀",}';
  const expectedJson = '// header\n{\n  "key": "😀"\n}\n';
  const expectedJsonc = '// header\n{\n  "key": "😀",\n}\n';
  assert.equal(
    await format(source, { filepath: "tsconfig.json" }),
    expectedJson,
  );
  assert.equal(await format(source, { filepath: "a.json" }), expectedJson);
  assert.equal(await format(source, { parser: "swc-json" }), expectedJson);
  assert.equal(await format(source, { filepath: "a.jsonc" }), expectedJsonc);
  assert.equal(await format(source, { parser: "swc-jsonc" }), expectedJsonc);
});

test("applies trailingComma only to JSONC output", async () => {
  const source = '{\n"key":1, // value\n}';
  const parser = "swc-jsonc";
  const expanded = '{\n  "key": 1, // value\n}\n';
  assert.equal(await format(source, { parser }), expanded);
  assert.equal(
    await format(source, { parser, trailingComma: "es5" }),
    expanded,
  );
  assert.equal(
    await format(source, { parser, trailingComma: "none" }),
    '{\n  "key": 1 // value\n}\n',
  );
  assert.equal(
    await format(source, { parser: "swc-json", trailingComma: "all" }),
    '{\n  "key": 1 // value\n}\n',
  );
});

test("forwards layout and object options to the JSON printer", async () => {
  const source = '{\n"key":1}';
  const options = { filepath: "a.json", useTabs: true, endOfLine: "crlf" };
  assert.equal(await format(source, options), '{\r\n\t"key": 1\r\n}\r\n');
  assert.equal(
    await format(source, {
      ...options,
      objectWrap: "collapse",
      bracketSpacing: false,
    }),
    '{"key": 1}\r\n',
  );
});

test("reports UTF-16 positions for syntax errors", async () => {
  const source = '{"😀":1,,}';
  await assert.rejects(format(source, { parser: "swc-json" }), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.equal(source.slice(error.start, error.end), ",");
    assert.deepEqual(error.loc.start, { line: 1, column: 9 });
    return true;
  });
});

test("formats JSONC Markdown fences with the registered plugin", async () => {
  const source = '~~~jsonc\n{"key":1,}\n~~~\n';
  const result = await prettier.format(source, {
    plugins: [markdown, json],
    parser: "swc-markdown",
  });
  assert.ok(result.includes('{ "key": 1 }'));
});
