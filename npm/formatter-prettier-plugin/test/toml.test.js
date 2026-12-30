import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import { printer } from "prettier/doc";
import { printers as builtinPrinters } from "prettier/plugins/estree";
import { printRange } from "@swc-next/formatter";
import * as css from "@swc-next/formatter-prettier-plugin/css";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import * as markup from "@swc-next/formatter-prettier-plugin/markup";
import * as toml from "@swc-next/formatter-prettier-plugin/toml";
import { formatRange } from "@swc-next/formatter-prettier-plugin/toml/native";

function format(source, options) {
  return prettier.format(source, {
    parser: "swc-toml",
    plugins: [toml],
    ...options,
  });
}

test("selects TOML from a filepath and forwards printer options", async () => {
  const source = 'k={title="文😀"}';
  const output = await prettier.format(source, {
    filepath: "Cargo.toml",
    plugins: [toml],
    singleQuote: true,
    bracketSpacing: false,
  });
  assert.equal(output, "k = {title = '文😀'}\n");

  const options = { printWidth: 12, tabWidth: 4, endOfLine: "crlf" };
  assert.equal(
    await format("a=[1,2,3]", options),
    "a = [\r\n    1,\r\n    2,\r\n    3\r\n]\r\n",
  );
});

test("checks TOML line endings for files and selections", async () => {
  const source = "x=1\ny=2";
  const cr = { endOfLine: "cr" };
  await assert.rejects(format(source, cr), RangeError);
  await assert.rejects(format(source, { ...cr, rangeEnd: 3 }), RangeError);

  const auto = { endOfLine: "auto" };
  await assert.rejects(format("x=1\ry=2", auto), RangeError);
  assert.equal(await format("x=1\r\ny=2", auto), "x = 1\r\ny = 2\r\n");
});

test("honors file pragmas in leading hash comments", async () => {
  const required = { requirePragma: true };
  assert.equal(await format("x=1", required), "x=1");
  assert.equal(
    await format("# @prettier\nx=1", required),
    "# @prettier\nx = 1\n",
  );
  assert.equal(
    await format("x=1", { insertPragma: true }),
    "# @format\n\nx = 1\n",
  );
  const ignored = "# @noformat\nx=1";
  assert.equal(await format(ignored, { checkIgnorePragma: true }), ignored);
});

test("reports UTF-16 error locations for documents and selections", async () => {
  const source = '# 😀\r\n"文😀" = [1,}';
  await assert.rejects(format(source), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.deepEqual(error.loc.start, { line: 2, column: 12 });
    assert.deepEqual(error.loc.end, { line: 2, column: 13 });
    return true;
  });
  assert.throws(
    () => formatRange(source, { start: 0, end: 1 }),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.equal(source.slice(error.start, error.end), "}");
      return true;
    },
  );
});

test("native TOML selections return UTF-16 bounds and a reusable document", () => {
  const source = '# 😀\r\nk=["文😀","ok"]\r\nother=2\r\n';
  const start = source.indexOf("文") + 2;
  const requested = { start, end: start + 1 };
  const selection = formatRange(source, requested, { singleQuote: true });
  const bounds = {
    start: source.indexOf("k="),
    end: source.indexOf("\r\nother"),
  };
  assert.deepEqual(printRange(source, selection), {
    ...bounds,
    replacement: "k = ['文😀', 'ok']",
  });
  const layout = { lineWidth: 10, indentWidth: 4, lineEnding: "crlf" };
  assert.deepEqual(printRange(source, selection, layout), {
    ...bounds,
    replacement: "k = [\r\n    '文😀',\r\n    'ok'\r\n]",
  });
  assert.equal(formatRange(source, { start, end: start }), null);
  assert.throws(
    () => formatRange(source, requested, { singleQuote: 1 }),
    TypeError,
  );
  assert.throws(
    () => formatRange(source, requested, { bracketSpacing: null }),
    TypeError,
  );
  assert.throws(
    () => formatRange(source, { start, end: source.length + 1 }),
    RangeError,
  );
});

test("the TOML range hook keeps surrounding source and line comments", () => {
  const parser = toml.parsers["swc-toml"];
  const swcPrinter = toml.printers[parser.astFormat];
  const source = 'before=1\nx= "😀" #tag\nafter=3\n';
  const start = source.indexOf("😀");
  const options = {
    rangeStart: start,
    rangeEnd: start + 2,
    singleQuote: true,
    printWidth: 80,
    tabWidth: 2,
  };
  const root = parser.parse(source, options);
  const { endNode } = swcPrinter.getRangeNodes([root], [root], options);
  const inner = { ...options, rangeStart: 0, rangeEnd: Infinity };
  const node = parser.parse(source.slice(0, parser.locEnd(endNode)), inner);
  const doc = swcPrinter.print({ node }, inner);
  assert.equal(
    printer.printDocToString(doc, inner).formatted,
    "before=1\nx = '😀'  # tag\nafter=3\n",
  );
});

const rangeHost = process.env.SWC_PRETTIER_RANGE_HOST;
test(
  "formats TOML selections through a range-aware Prettier host",
  {
    skip:
      !rangeHost &&
      !builtinPrinters.estree.getRangeNodes &&
      "requires Prettier's getRangeNodes hook",
  },
  async () => {
    const host = rangeHost ? await import(rangeHost) : prettier;
    const source = '# 😀\nx=1\ny={k="a"}\nz=3\n';
    const start = source.indexOf("k=");
    const output = await host.format(source, {
      plugins: [toml],
      parser: "swc-toml",
      rangeStart: start,
      rangeEnd: start + 1,
      singleQuote: true,
    });
    assert.equal(output, "# 😀\nx=1\ny = { k = 'a' }\nz=3\n");
  },
);

test("Markdown fences and front matter share the registered TOML plugin", async () => {
  const source = "+++\ntitle='doc'\n+++\n\n```toml\nk='v'\n```\n";
  const expected = '+++\ntitle = "doc"\n+++\n\n```toml\nk = "v"\n```\n';
  for (const parser of ["swc-markdown", "swc-mdx"]) {
    const options = { parser, plugins: [markdown, toml] };
    assert.equal(await format(source, options), expected);
    assert.equal(await format(source, { parser, plugins: [markdown] }), source);
    const disabled = { ...options, embeddedLanguageFormatting: "off" };
    assert.equal(await format(source, disabled), source);
  }
});

test("front matter falls back to the original header on errors or unsafe markers", async () => {
  for (const parser of ["swc-css", "swc-html", "swc-markdown", "swc-mdx"]) {
    const options = { parser, plugins: [css, markup, markdown, toml] };
    assert.equal(await format("+++\nx=1\n+++\n", options), "+++\nx = 1\n+++\n");
    const invalid = "+++\nx= [\n+++\n";
    assert.equal(await format(invalid, options), invalid);
    const unsafe = '+++\nx="+++"\n+++\n';
    assert.equal(await format(unsafe, options), unsafe);
  }
});
