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

async function formatSelection(source, selected, overrides) {
  const parser = yaml.parsers["swc-yaml"];
  const swcPrinter = yaml.printers[parser.astFormat];
  const start = source.indexOf(selected);
  assert.notEqual(start, -1);
  const options = {
    rangeStart: start,
    rangeEnd: start + selected.length,
    printWidth: 80,
    tabWidth: 2,
    ...overrides,
  };
  const root = parser.parse(source, options);
  const { endNode } = swcPrinter.getRangeNodes([root], [root], options);
  const fragment = source.slice(0, parser.locEnd(endNode));
  const inner = { ...options, rangeStart: 0, rangeEnd: Infinity };
  const node = await swcPrinter.preprocess(
    parser.parse(fragment, inner),
    inner,
  );
  assert.equal(swcPrinter.embed({ node }, inner), undefined);
  const doc = swcPrinter.print({ node }, inner);
  return printer.printDocToString(doc, inner).formatted;
}

test("the YAML range hook keeps the surrounding source and printer options", async () => {
  const source = 'first:   😀\nroot:\n  title:   "Hi"\n  last:   2\n';
  const formatted = await formatSelection(source, "H", { singleQuote: true });
  assert.equal(formatted, "first:   😀\nroot:\n  title: 'Hi'\n  last:   2\n");
});

test("YAML configuration ranges prefer JSON and preserve surrounding text", async () => {
  const options = { filepath: ".prettierrc", singleQuote: true };
  const source = '{"semi":false,"singleQuote":true}\n';
  assert.equal(
    await format(source, options),
    '{ "semi": false, "singleQuote": true }\n',
  );
  assert.equal(await formatSelection(source, "false", options), source);

  const config = '{"rules":{\n"color":"red"},"other":  1}\n';
  for (const filepath of [
    ".prettierrc",
    "dir/.stylelintrc",
    "dir\\.lintstagedrc",
  ]) {
    const formatted = await formatSelection(config, '{\n"color":"red"}', {
      filepath,
      singleQuote: true,
      objectWrap: "collapse",
    });
    assert.equal(formatted, '{"rules":{ "color": "red" },"other":  1}\n');
  }
});

test("YAML configuration ranges fall back to YAML only for JSON syntax errors", async () => {
  const options = { filepath: ".prettierrc", singleQuote: true };
  const source = 'semi:   false\nendOfLine:   "lf"\n';
  const formatted = await formatSelection(source, "lf", options);
  assert.equal(formatted, "semi:   false\nendOfLine: 'lf'\n");

  const json = '{"semi":false}\n';
  await assert.rejects(
    formatSelection(json, "false", { ...options, objectWrap: "invalid" }),
    TypeError,
  );
});

test("YAML ranges respect the file type and embedded formatting option", async () => {
  const source = '{"semi":false}\n';
  const yamlFile = { filepath: "config.yaml", singleQuote: true };
  const noEmbeds = {
    filepath: ".prettierrc",
    singleQuote: true,
    embeddedLanguageFormatting: "off",
  };
  for (const options of [yamlFile, noEmbeds]) {
    const formatted = await formatSelection(source, "false", options);
    assert.equal(formatted, await format(source, options));
  }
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
