import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";
import * as css from "@swc-next/formatter-prettier-plugin/css";
import * as graphql from "@swc-next/formatter-prettier-plugin/graphql";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import * as json from "@swc-next/formatter-prettier-plugin/json";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import * as markup from "@swc-next/formatter-prettier-plugin/markup";
import * as toml from "@swc-next/formatter-prettier-plugin/toml";
import * as yaml from "@swc-next/formatter-prettier-plugin/yaml";

test("all parsers synchronously wrap the source for both full and partial input", () => {
  const source = " \tvalue\n";
  for (const plugin of [
    css,
    graphql,
    javascript,
    json,
    markdown,
    markup,
    toml,
    yaml,
  ]) {
    for (const parser of Object.values(plugin.parsers)) {
      const options = { rangeStart: 2, rangeEnd: 3, tabWidth: 4 };
      const root = parser.parse(source);
      assert.equal(root.source, source);
      assert.equal(parser.locStart(root), 0);
      assert.equal(parser.locEnd(root), source.length);
      assert.deepEqual(parser.parse(source, options), root);
      const printer = plugin.printers[parser.astFormat];
      const { startNode, endNode } = printer.getRangeNodes(
        [root],
        [root],
        options,
      );
      assert.equal(parser.locStart(startNode), 0);
      assert.equal(parser.locEnd(endNode), source.trimEnd().length);
    }
  }
});

test("Markdown and MDX defer binding initialization until printing", async () => {
  const require = createRequire(import.meta.url);
  const binding = require.resolve("../dist/binding.js");
  const source = "hello  world\n";
  const prints = [];
  for (const [name, parser] of Object.entries(markdown.parsers)) {
    const printer = markdown.printers[parser.astFormat];
    const options = { parser: name, rangeStart: 1, rangeEnd: 2 };
    const root = parser.parse(source, options);
    const { endNode } = printer.getRangeNodes([root], [root], options);
    const node = parser.parse(endNode.source);
    prints.push(printer.embed({ node }, options));
    prints.push(() =>
      printer.print(
        { node },
        { ...options, embeddedLanguageFormatting: "off" },
      ),
    );
  }
  assert.equal(require.cache[binding], undefined);
  for (const print of prints) assert.ok(await print(() => ""));
  assert.ok(require.cache[binding]?.loaded);
});

test("native document producers leave width and indentation to the printer", async () => {
  const options = {
    get lineWidth() {
      assert.fail("read lineWidth during document construction");
    },
    get indentWidth() {
      assert.fail("read indentWidth during document construction");
    },
    get indentStyle() {
      assert.fail("read indentStyle during document construction");
    },
  };
  async function check(language, source) {
    const { formatRange } = await import(
      `@swc-next/formatter-prettier-plugin/${language}/native`
    );
    const range = { start: 0, end: source.length };
    const selected = formatRange(source, range, options);
    assert.ok(selected.docBuffer instanceof Uint8Array);
  }
  await check("css", "a{color:red}");
  await check("graphql", "{name}");
  await check("javascript", "let x=1");
  await check("json", "[1,2]");
  await check("markdown", "```js\napp.use(router).listen(3000)\n```");
  await check("markup", "<script>let x=1</script>");
  await check("toml", "x=1");
  await check("yaml", "x:   1");
});
