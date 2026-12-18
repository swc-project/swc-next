import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import { printer } from "prettier/doc";
import { printers as builtinPrinters } from "prettier/plugins/estree";
import { printRange } from "@swc-next/formatter";
import * as json from "@swc-next/formatter-prettier-plugin/json";
import { formatRange } from "@swc-next/formatter-prettier-plugin/json/native";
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

test("selects JSON.stringify and limits sorting to package.json", async () => {
  const source = '{"version":1,"name":"pkg"}';
  const original = '{\n  "version": 1,\n  "name": "pkg"\n}\n';
  const sorted = '{\n  "name": "pkg",\n  "version": 1\n}\n';
  const filepath = "app/package.json";
  const sortPackageJson = true;

  assert.equal(await format(source, { filepath }), original);
  assert.equal(await format(source, { filepath, sortPackageJson }), sorted);
  assert.equal(
    await format(source, { parser: "swc-json-stringify", sortPackageJson }),
    original,
  );
  assert.equal(
    await format(source, { filepath, parser: "swc-json", sortPackageJson }),
    '{ "version": 1, "name": "pkg" }\n',
  );
  for (const path of ["package-lock.json", "composer.json", "app.importmap"]) {
    assert.equal(
      await format(source, { filepath: path, sortPackageJson }),
      original,
    );
  }
  for (const path of ["my-package.json", "package.jsonc"]) {
    assert.equal(
      await format(source, { filepath: path, sortPackageJson }),
      '{ "version": 1, "name": "pkg" }\n',
    );
  }
  await assert.rejects(format("[1,]", { filepath }), SyntaxError);
});

test("native JSON.stringify ranges use the manifest path and select the full source", () => {
  const source = '{"version":1,"name":"pkg"}';
  const range = { start: 2, end: 3 };
  const options = { filepath: "dir\\package.json", sortPackageJson: true };
  const selected = formatRange(source, range, options);
  assert.deepEqual(printRange(source, selected), {
    start: 0,
    end: source.length,
    replacement: '{\n  "name": "pkg",\n  "version": 1\n}\n',
  });

  const anonymous = formatRange(source, range, {
    lang: "json-stringify",
    sortPackageJson: true,
  });
  assert.equal(
    printRange(source, anonymous).replacement,
    '{\n  "version": 1,\n  "name": "pkg"\n}\n',
  );
  assert.equal(formatRange(source, { start: 1, end: 1 }, options), null);
  assert.throws(
    () => formatRange(source, range, { sortPackageJson: "true" }),
    TypeError,
  );
  assert.throws(
    () => formatRange(source, range, { lang: "package.json" }),
    TypeError,
  );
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

test("resolves JSON Markdown fences by language name", async (t) => {
  const parse = t.mock.method(json.parsers["swc-json-stringify"], "parse");
  const options = { parser: "swc-markdown", plugins: [markdown, json] };

  const stringify = "```json.stringify\n[1,2]\n```\n";
  assert.equal(
    await prettier.format(stringify, options),
    "```json.stringify\n[\n  1,\n  2\n]\n```\n",
  );
  assert.equal(parse.mock.callCount(), 1);

  const unknown = "```json-stringify\n[1,2]\n```\n";
  assert.equal(await prettier.format(unknown, options), unknown);

  const plain = "```json\n[1,2]\n```\n";
  assert.equal(await prettier.format(plain, options), "```json\n[1, 2]\n```\n");
});

test("formats JSONC Markdown fences with the registered plugin", async () => {
  const source = '~~~jsonc\n{"key":1,}\n~~~\n';
  const result = await prettier.format(source, {
    plugins: [markdown, json],
    parser: "swc-markdown",
  });
  assert.ok(result.includes('{ "key": 1 }'));
});

test("does not sort a Markdown fence named package.json", async () => {
  const result = await prettier.format(
    '~~~package.json\n{"z":1,"name":"a"}\n~~~\n',
    {
      plugins: [markdown, json],
      filepath: "README.md",
      parser: "swc-markdown",
      sortPackageJson: true,
    },
  );
  assert.ok(result.includes('{\n  "z": 1,\n  "name": "a"\n}'));
});

test("native ranges exchange UTF-16 bounds and JSONC options with the host", () => {
  const source = '\uFEFF{\r\n  "😀": {\r\n"x":1,}, // keep\r\n"b":2,\r\n}';
  const start = source.indexOf("{", 2);
  const requested = { start, end: start + 1 };
  const options = { lang: "jsonc", trailingCommas: "none" };
  const selected = formatRange(source, requested, options);
  assert.ok(selected.docBuffer instanceof Uint8Array);
  assert.deepEqual(printRange(source, selected, { lineEnding: "crlf" }), {
    start,
    end: source.indexOf("}") + 1,
    replacement: '{\r\n    "x": 1\r\n  }',
  });

  const collapsed = formatRange(source, requested, {
    ...options,
    bracketSpacing: false,
    objectWrap: "collapse",
  });
  assert.equal(printRange(source, collapsed).replacement, '{"x": 1}');

  const half = source.indexOf("😀") + 1;
  const key = formatRange(source, { start: half, end: half + 1 }, options);
  assert.equal(source.slice(key.start, key.end), '"😀"');
  assert.equal(printRange(source, key), null);
  assert.equal(formatRange(source, { start: half, end: half }, options), null);
});

test("native JSON selection errors refer to the complete source", () => {
  const source = '["😀",[1,2],,]';
  const range = { start: 1, end: 2 };
  assert.throws(
    () => formatRange(source, range),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.equal(error.start, source.lastIndexOf(","));
      return true;
    },
  );
  assert.throws(() => formatRange(source, { start: 2, end: 1 }), RangeError);
  assert.throws(() => formatRange(source, range, { lang: "js" }), TypeError);
});

test("the JSON printer keeps the selection across Prettier's two parses", async () => {
  const source = '{"😀":[1,2],"b":[3,4]}  \n\n';
  const parser = json.parsers["swc-json"];
  const swcPrinter = json.printers[parser.astFormat];
  const start = source.indexOf("[");
  const options = { rangeStart: start, rangeEnd: start + 1, tabWidth: 2 };
  const root = parser.parse(source, options);
  const { startNode, endNode } = swcPrinter.getRangeNodes(
    [root],
    [root],
    options,
  );
  const fragment = source.slice(
    parser.locStart(startNode),
    parser.locEnd(endNode),
  );
  assert.equal(fragment, source.trimEnd());
  const inner = { ...options, rangeStart: 0, rangeEnd: Infinity };
  const node = await swcPrinter.preprocess(
    parser.parse(fragment, inner),
    inner,
  );
  const doc = swcPrinter.print({ node }, inner);
  const { formatted } = printer.printDocToString(doc, {
    printWidth: 80,
    tabWidth: 2,
  });
  assert.equal(formatted.trimEnd(), fragment.replace("[1,2]", "[1, 2]"));
});

const rangeHost = process.env.SWC_PRETTIER_RANGE_HOST;
const skipRange =
  !rangeHost &&
  !builtinPrinters.estree.getRangeNodes &&
  "requires Prettier's getRangeNodes hook";
test(
  "Prettier keeps the package.json path when expanding a selection",
  { skip: skipRange },
  async () => {
    const host = rangeHost ? await import(rangeHost) : prettier;
    const source = '{"version":1,"name":"pkg"}\r\n';
    const result = await host.format(source, {
      plugins: [json],
      filepath: "package.json",
      parser: "swc-json-stringify",
      sortPackageJson: true,
      endOfLine: "auto",
      rangeStart: 1,
      rangeEnd: 3,
    });
    assert.equal(result, '{\r\n  "name": "pkg",\r\n  "version": 1\r\n}\r\n');
  },
);

test(
  "Prettier preserves JSONC comments, cursor and line endings around a range",
  { skip: skipRange },
  async () => {
    const host = rangeHost ? await import(rangeHost) : prettier;
    const source =
      '\uFEFF{\r\n\t"😀": [1,2,3], // keep\r\n"b":[4,5],\r\n}\r\n  \r\n';
    const start = source.indexOf("[");
    const result = await host.formatWithCursor(source, {
      plugins: [json],
      parser: "swc-jsonc",
      rangeStart: start,
      rangeEnd: start + 1,
      printWidth: 12,
      endOfLine: "auto",
      cursorOffset: source.indexOf("keep"),
    });
    const expected = source.replace("[1,2,3]", "[\r\n    1, 2, 3,\r\n  ]");
    assert.equal(result.formatted, expected);
    assert.equal(result.cursorOffset, expected.indexOf("keep"));
  },
);
