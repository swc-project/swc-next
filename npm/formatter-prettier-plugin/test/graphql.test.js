import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import { printer } from "prettier/doc";
import { printRange } from "@swc-next/formatter";
import * as graphql from "@swc-next/formatter-prettier-plugin/graphql";
import { formatRange } from "@swc-next/formatter-prettier-plugin/graphql/native";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";

function format(source, options) {
  return prettier.format(source, {
    parser: "swc-graphql",
    plugins: [graphql],
    ...options,
  });
}

test("forwards GraphQL layout options and pragmas", async () => {
  assert.equal(
    await format("{ f(x:{a:1 b:2}) }", {
      bracketSpacing: false,
      tabWidth: 4,
      endOfLine: "crlf",
    }),
    "{\r\n    f(x: {a: 1, b: 2})\r\n}\r\n",
  );

  assert.equal(await format("{a}", { requirePragma: true }), "{a}");
  assert.equal(
    await format("{a}", { insertPragma: true }),
    "# @format\n\n{\n  a\n}\n",
  );
  const ignored = "# @noformat\n{a}\n";
  assert.equal(await format(ignored, { checkIgnorePragma: true }), ignored);
});

test("reports GraphQL errors at UTF-16 source offsets", async () => {
  const source = 'query { f(x: "😀") ? }';
  await assert.rejects(format(source), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.equal(source.slice(error.start, error.end), "?");
    assert.deepEqual(error.loc.start, { line: 1, column: 20 });
    return true;
  });
});

test("native GraphQL ranges exchange UTF-16 offsets and syntax options", () => {
  const source = "# 😀\r\nquery A{a}\r\nquery B{f(x:{i:1})}\r\n";
  const start = source.indexOf("f(");
  const requested = { start, end: start + 1 };
  const selected = formatRange(source, requested, { bracketSpacing: false });
  assert.deepEqual(printRange(source, selected, { lineEnding: "crlf" }), {
    start: source.indexOf("query B"),
    end: source.lastIndexOf("}") + 1,
    replacement: "query B {\r\n  f(x: {i: 1})\r\n}",
  });
  assert.equal(formatRange(source, { start, end: start }), null);
  assert.throws(
    () => formatRange(source, requested, { bracketSpacing: 0 }),
    TypeError,
  );
});

test("expands a UTF-16 selection to a GraphQL definition", async () => {
  const source = "# 😀\nquery A{a}\nquery B{b}\n";
  const parser = graphql.parsers["swc-graphql"];
  const swcPrinter = graphql.printers[parser.astFormat];
  const start = source.indexOf("b");
  const options = {
    rangeStart: start,
    rangeEnd: start + 1,
    tabWidth: 2,
    bracketSpacing: true,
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
  assert.equal(formatted, "# 😀\nquery A{a}\nquery B {\n  b\n}\n");
});

test("uses swc-graphql in JavaScript templates and Markdown fences", async (t) => {
  const parse = t.mock.method(graphql.parsers["swc-graphql"], "parse");
  const plugins = [javascript, markdown, graphql];
  const js = await prettier.format("gql`query{a} ${fragment}`", {
    parser: "swc",
    plugins,
  });
  assert.equal(js, "gql`\n  query {\n    a\n  }\n  ${fragment}\n`;\n");
  assert.equal(parse.mock.callCount(), 1);

  const md = await prettier.format("```gql\nquery{a}\n```\n", {
    parser: "swc-markdown",
    plugins,
  });
  assert.equal(md, "```gql\nquery {\n  a\n}\n```\n");
  assert.equal(parse.mock.callCount(), 2);
});
