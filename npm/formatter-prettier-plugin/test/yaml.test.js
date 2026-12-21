import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import { printer } from "prettier/doc";
import { printRange } from "@swc-next/formatter";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import * as yaml from "@swc-next/formatter-prettier-plugin/yaml";
import { formatRange } from "@swc-next/formatter-prettier-plugin/yaml/native";

function format(source, options) {
  return prettier.format(source, {
    parser: "swc-yaml",
    plugins: [yaml],
    ...options,
  });
}

test("forwards YAML layout and scalar options", async () => {
  assert.equal(
    await format('group:\n  options: { title: "Hello" }\n', {
      tabWidth: 4,
      singleQuote: true,
      bracketSpacing: false,
    }),
    "group:\n    options: {title: 'Hello'}\n",
  );

  assert.equal(
    await format("list: [alpha, beta, gamma]\n", {
      printWidth: 15,
      trailingComma: "none",
    }),
    "list:\n  [\n    alpha,\n    beta,\n    gamma\n  ]\n",
  );

  assert.equal(
    await format("title: hello\n  world\n", { proseWrap: "never" }),
    "title: hello world\n",
  );
});

test("reports YAML errors at UTF-16 source offsets", async () => {
  const source = "[文😀}\n";
  await assert.rejects(format(source), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.equal(source.slice(error.start, error.end), "}");
    assert.deepEqual(error.loc.start, { line: 1, column: 5 });
    return true;
  });
});

test("native YAML ranges preserve UTF-16 offsets and forward layout options", () => {
  const source =
    '文:   1\r\nroot:\r\n  name:   {greeting: "😀"}\r\n  last:  2\r\n';
  const start = source.indexOf("😀") + 1;
  const selection = { start, end: start + 1 };
  const options = {
    indentWidth: 4,
    singleQuote: true,
    bracketSpacing: false,
    trailingCommas: "none",
  };
  const document = formatRange(source, selection, options);
  const bounds = {
    start: source.indexOf("name"),
    end: source.indexOf("}") + 1,
  };
  assert.deepEqual(printRange(source, document), {
    ...bounds,
    replacement: "name: {greeting: '😀'}",
  });
  const layout = { lineWidth: 18, indentWidth: 4, lineEnding: "crlf" };
  assert.deepEqual(printRange(source, document, layout), {
    ...bounds,
    replacement: "name:\r\n      {\r\n          greeting: '😀'\r\n      }",
  });
  assert.equal(formatRange(source, { start, end: start }), null);
  assert.throws(
    () => formatRange(source, selection, { indentWidth: 65 }),
    RangeError,
  );
  assert.throws(
    () => formatRange(source, selection, { proseWrap: "sometimes" }),
    TypeError,
  );
});

test("reports native YAML range errors against the original source", () => {
  const source = "# 😀\r\nx:   1\r\nbad: [文}\r\n";
  const start = source.indexOf("x");
  assert.throws(
    () => formatRange(source, { start, end: start + 1 }),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.equal(source.slice(error.start, error.end), "}");
      return true;
    },
  );
  assert.throws(
    () => formatRange(source, { start, end: source.length + 1 }),
    RangeError,
  );
});

test("the YAML range hook keeps the surrounding source and printer options", async () => {
  const source = 'first:   😀\nroot:\n  title:   "Hi"\n  last:   2\n';
  const parser = yaml.parsers["swc-yaml"];
  const swcPrinter = yaml.printers[parser.astFormat];
  const start = source.indexOf("Hi");
  const options = {
    rangeStart: start,
    rangeEnd: start + 1,
    tabWidth: 2,
    singleQuote: true,
  };
  const root = parser.parse(source, options);
  const { endNode } = swcPrinter.getRangeNodes([root], [root], options);
  const fragment = source.slice(0, parser.locEnd(endNode));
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
  assert.equal(formatted, "first:   😀\nroot:\n  title: 'Hi'\n  last:   2\n");
});

test("uses swc-yaml for Markdown front matter and fenced blocks", async (t) => {
  const parse = t.mock.method(yaml.parsers["swc-yaml"], "parse");
  const body = "message: |+\n  value\n\n";
  const fence = "```yaml\n" + body + "```\n";
  const options = {
    parser: "swc-markdown",
    plugins: [markdown, yaml],
    singleQuote: true,
  };
  const result = await prettier.format(
    '---\ntitle:    "Hi"\n---\n\n' + fence,
    options,
  );
  assert.deepEqual(
    parse.mock.calls.map(({ arguments: args }) => args[0]).sort(),
    [body, 'title:    "Hi"\n'],
  );
  assert.equal(result, "---\ntitle: 'Hi'\n---\n\n" + fence);

  const frontMatter = "---\n" + body + "---\n";
  assert.equal(await prettier.format(frontMatter, options), frontMatter);
});

test("preserves YAML block endings in Prettier Markdown hosts", async () => {
  const source = "```yaml\nmessage:   |+\n  value\n\n```\n";
  for (const parser of ["markdown", "mdx", "remark"]) {
    const result = await prettier.format(source, { parser, plugins: [yaml] });
    assert.equal(result, "```yaml\nmessage: |+\n  value\n\n```\n");
  }
});
