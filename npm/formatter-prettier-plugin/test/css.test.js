import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import { printer } from "prettier/doc";
import { printers as builtinPrinters } from "prettier/plugins/estree";
import { printRange } from "@swc-next/formatter";
import { formatRange } from "@swc-next/formatter-prettier-plugin/css/native";
import * as css from "@swc-next/formatter-prettier-plugin/css";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";

function format(source, options) {
  return prettier.format(source, {
    plugins: [css],
    parser: "swc-css",
    ...options,
  });
}

test("infers stylesheets by path and accepts explicit dialects", async () => {
  const plugins = [css];
  for (const filepath of ["a.css", "a.wxss", "a.pcss", "a.postcss"]) {
    assert.equal(
      await prettier.format("a{b:c}", { plugins, filepath }),
      "a {\n  b: c;\n}\n",
    );
  }
  const scss = "$n:1;";
  assert.equal(
    await prettier.format(scss, { plugins, filepath: "x.scss" }),
    "$n: 1;\n",
  );
  assert.equal(await format(scss, { filepath: "x.SCSS" }), "$n: 1;\n");
  assert.equal(
    await format(scss, { parser: "swc-scss", filepath: "x.less" }),
    "$n: 1;\n",
  );

  const less = "@n:1;";
  assert.equal(
    await prettier.format(less, { plugins, filepath: "x.less" }),
    "@n: 1;\n",
  );
  assert.equal(await format(less, { filepath: "x.less" }), "@n: 1;\n");
  assert.equal(
    await format(less, { parser: "swc-less", filepath: "x.scss" }),
    "@n: 1;\n",
  );
});

test("forwards stylesheet layout, quotes, commas and front matter options", async () => {
  const source = 'a{content:"Hi"}';
  const options = { singleQuote: true, tabWidth: 4, endOfLine: "crlf" };
  const output = await format(source, options);
  assert.equal(output, "a {\r\n    content: 'Hi';\r\n}\r\n");
  assert.equal(await format(output, options), output);

  assert.equal(
    await format("$sizes:(small:1,large:2);", {
      filepath: "a.scss",
      trailingComma: "none",
    }),
    "$sizes: (\n  small: 1,\n  large: 2\n);\n",
  );

  const header = "---\nfoo: [1,2]\n---\n";
  assert.equal(
    await format(header + "a{b:c}"),
    "---\nfoo: [1, 2]\n---\n\na {\n  b: c;\n}\n",
  );
  assert.equal(
    await format(header + "a{b:c}", { embeddedLanguageFormatting: "off" }),
    header + "\na {\n  b: c;\n}\n",
  );
});

test("respects stylesheet pragmas and keeps charset first", async () => {
  assert.equal(await format("a{b:c}", { requirePragma: true }), "a{b:c}");
  const ignored = "/* @noformat */\na{b:c}";
  assert.equal(await format(ignored, { checkIgnorePragma: true }), ignored);
  const header = "---\nkey: value\n---\n";
  const marked = await format(header + "a{b:c}", { insertPragma: true });
  assert.equal(marked, header + "\n/** @format */\n\na {\n  b: c;\n}\n");
  assert.equal(await format(marked, { insertPragma: true }), marked);
  const charset = '@charset "UTF-8";\n';
  assert.equal(await format(charset, { insertPragma: true }), charset);
  const toml = "+++\ntitle  = 'Hi'\n+++\n";
  assert.equal(
    await format(toml + charset, { insertPragma: true }),
    toml + "\n" + charset,
  );
});

test("reports stylesheet errors at UTF-16 offsets", async () => {
  const source = "/*😀*/a{color:red)}";
  await assert.rejects(format(source), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.equal(source.slice(error.start, error.end), ")");
    assert.deepEqual(error.loc.start, {
      line: 1,
      column: source.indexOf(")") + 1,
    });
    return true;
  });
});

test("routes Markdown fences through the registered stylesheet parsers", async (t) => {
  const scss = t.mock.method(css.parsers["swc-scss"], "parse");
  const less = t.mock.method(css.parsers["swc-less"], "parse");
  for (const parser of ["swc-markdown", "swc-mdx", "markdown"]) {
    const result = await prettier.format(
      "```scss\n$n:1;\n```\n\n```less\n@n:2;\n```\n",
      {
        parser,
        plugins: [markdown, css],
        filepath: "doc.md",
      },
    );
    assert.equal(result, "```scss\n$n: 1;\n```\n\n```less\n@n: 2;\n```\n");
  }
  assert.equal(scss.mock.callCount(), 3);
  assert.equal(less.mock.callCount(), 3);
});

test("native ranges retain UTF-16 boundaries and dialect options", () => {
  const source = '/*😀*/\r\n.a{width:0;content:"ok"}\r\n';
  const start = source.indexOf("ok");
  const edit = formatRange(
    source,
    { start, end: start + 1 },
    { singleQuote: true },
  );
  assert.deepEqual(printRange(source, edit, { lineEnding: "crlf" }), {
    start: source.indexOf("content"),
    end: source.indexOf("}"),
    replacement: "content: 'ok';",
  });
  assert.equal(formatRange(source, { start, end: start }), null);
  assert.throws(() => formatRange(source, { start: 4, end: 3 }), RangeError);
  const emoji = 'a{content:"😀"}';
  const half = emoji.indexOf("😀") + 1;
  const touched = formatRange(emoji, { start: half, end: half + 1 });
  assert.equal(printRange(emoji, touched).replacement, 'content: "😀";');
  assert.throws(
    () => formatRange(source, { start, end: start + 1 }, { dialect: "sass" }),
    TypeError,
  );

  const adjacent = "\u00a0a{}b{color:red}";
  const rule = formatRange(adjacent, { start: 4, end: 5 });
  assert.equal(printRange(adjacent, rule).replacement, "b {\n  color: red;\n}");

  const scss = "$sizes:(a:1,b:2);.x{}";
  const map = formatRange(
    scss,
    { start: 8, end: 9 },
    { filepath: "sizes.scss", trailingCommas: "none" },
  );
  assert.equal(
    printRange(scss, map).replacement,
    "$sizes: (\n  a: 1,\n  b: 2\n);",
  );

  const less = "@n:1;.x{}";
  const binding = formatRange(less, { start: 0, end: 2 }, { dialect: "less" });
  assert.equal(printRange(less, binding).replacement, "@n: 1;");
});

function printSelection(source, target) {
  const parser = css.parsers["swc-css"];
  const plugin = css.printers[parser.astFormat];
  const start = source.indexOf(target);
  const options = {
    rangeStart: start,
    rangeEnd: start + 1,
    printWidth: 80,
    tabWidth: 2,
  };
  const root = parser.parse(source, options);
  const { endNode } = plugin.getRangeNodes([root], [root], options);
  const inner = { ...options, rangeStart: 0, rangeEnd: Infinity };
  const node = parser.parse(source.slice(0, parser.locEnd(endNode)), inner);
  const doc = plugin.print({ node }, inner);
  return printer.printDocToString(doc, inner).formatted;
}

test("the range hook preserves unselected source and indentation", () => {
  const source = "/*😀*/\n.a{width:0;color:red} .b{}\n";
  assert.equal(
    printSelection(source, "red"),
    "/*😀*/\n.a{width:0;color: red;} .b{}\n",
  );

  const adjacent = "  /* note\u2028 */b{color:red}";
  assert.equal(
    printSelection(adjacent, "b{"),
    "  /* note\u2028 */b {\n    color: red;\n  }\n",
  );
});

const rangeHost = process.env.SWC_PRETTIER_RANGE_HOST;
test(
  "formats stylesheet selections through a range-aware Prettier host",
  {
    skip:
      !rangeHost &&
      !builtinPrinters.estree.getRangeNodes &&
      "requires Prettier's getRangeNodes hook",
  },
  async () => {
    const host = rangeHost ? await import(rangeHost) : prettier;
    const source = "/*😀*/\n.a{width:0;color:red} .b{}\n";
    const start = source.indexOf("red");
    for (const parser of ["swc-css", "swc-scss", "swc-less"]) {
      const output = await host.format(source, {
        plugins: [css],
        parser,
        rangeStart: start,
        rangeEnd: start + 1,
      });
      assert.equal(output, "/*😀*/\n.a{width:0;color: red;} .b{}\n");
    }
  },
);
