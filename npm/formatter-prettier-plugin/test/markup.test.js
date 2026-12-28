import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import { printer } from "prettier/doc";
import { printers as builtinPrinters } from "prettier/plugins/estree";
import * as html from "prettier/plugins/html";
import { printRange } from "@swc-next/formatter";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import * as markup from "@swc-next/formatter-prettier-plugin/markup";
import { formatRange } from "@swc-next/formatter-prettier-plugin/markup/native";

function format(source, options) {
  return prettier.format(source, { plugins: [markup], ...options });
}

test("infers markup parsers and passes options to embedded formatters", async () => {
  const infer = async (filepath) =>
    (await prettier.getFileInfo(filepath, { plugins: [markup] }))
      .inferredParser;
  assert.equal(await infer("page.html"), "swc-html");
  assert.equal(await infer("app.component.html"), "swc-angular");
  assert.equal(await infer("app.vue"), "swc-vue");
  assert.equal(await infer("page.astro"), "swc-astro");
  assert.equal(await infer("app.svelte"), "swc-svelte");
  assert.equal(await infer("feed.xml"), "swc-xml");
  assert.equal(await infer("icon.svg"), "swc-xml");

  const source = "<script>let x=1</script>";
  assert.equal(
    await format(source, {
      filepath: "app.vue",
      vueIndentScriptAndStyle: true,
      semi: false,
    }),
    "<script>\n  let x = 1\n</script>\n",
  );
  assert.equal(
    await format(source, {
      filepath: "page.html",
      embeddedLanguageFormatting: "off",
    }),
    source + "\n",
  );
  assert.equal(
    await format('<script type="application/json">{"a":1}</script>', {
      parser: "swc-html",
      bracketSpacing: false,
    }),
    '<script type="application/json">\n  {"a": 1}\n</script>\n',
  );
});

test("applies file pragmas at the plugin boundary", async () => {
  const source = "<p   >ok</p>";
  for (const parser of ["swc-html", "swc-vue", "swc-angular"]) {
    assert.equal(await format(source, { parser, requirePragma: true }), source);
    assert.equal(
      await format(source, { parser, insertPragma: true }),
      "<!-- @format -->\n\n<p>ok</p>\n",
    );
    const ignored = "<!-- @noformat -->\n" + source;
    assert.equal(
      await format(ignored, { parser, checkIgnorePragma: true }),
      ignored,
    );
  }
  assert.equal(
    await format(source, { parser: "swc-svelte", requirePragma: true }),
    source,
  );
  assert.equal(
    await format(source, { parser: "swc-xml", insertPragma: true }),
    "<p>ok</p>\n",
  );
});

test("returns the selected markup node at UTF-16 offsets", () => {
  const source = '<main  >😀<p  id="a">Hi</p><p   >keep</p></main>';
  const start = source.indexOf("id");
  const selected = { start, end: start + 1 };
  const doc = formatRange(source, selected, { filepath: "page.html" });
  assert.deepEqual(printRange(source, doc), {
    start: source.indexOf("<p"),
    end: source.indexOf("</p>") + 4,
    replacement: '<p id="a">Hi</p>',
  });
  assert.equal(formatRange(source, { start, end: start }), null);
  assert.throws(() => formatRange(source, { start, end: 1 }), RangeError);
  assert.throws(
    () => formatRange(source, selected, { dialect: "jsx" }),
    TypeError,
  );

  const adjacent = "\u00a0<div><p>x</p><p>y</p></div>";
  const block = formatRange(adjacent, { start: 1, end: 2 });
  assert.equal(
    printRange(adjacent, block).replacement,
    "<div>\n  <p>x</p>\n  <p>y</p>\n</div>",
  );
});

test("the range hook preserves unselected component sections", () => {
  const source = "<p   >{a+1}</p><script>let a=1</script>\n";
  const parser = markup.parsers["swc-svelte"];
  const plugin = markup.printers[parser.astFormat];
  const start = source.indexOf("a+1");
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
  assert.equal(
    printer.printDocToString(doc, inner).formatted,
    "<p   >{a + 1}</p><script>let a=1</script>\n",
  );
});

const rangeHost = process.env.SWC_PRETTIER_RANGE_HOST;
test(
  "formats selections through a range-aware Prettier host",
  {
    skip:
      !rangeHost &&
      !builtinPrinters.estree.getRangeNodes &&
      "requires Prettier's getRangeNodes hook",
  },
  async () => {
    const host = rangeHost ? await import(rangeHost) : prettier;
    const input =
      '<template  ><item   id="x">one</item><item   >two</item></template>\n';
    const rangeStart = input.indexOf("id");
    for (const parser of Object.keys(markup.parsers)) {
      const output = await host.format(input, {
        plugins: [markup],
        parser,
        rangeStart,
        rangeEnd: rangeStart + 1,
      });
      assert.equal(
        output,
        '<template  ><item id="x">one</item><item   >two</item></template>\n',
      );
    }
  },
);

test("selects the registered markup guest for templates and fences", async (t) => {
  const parseHtml = t.mock.method(markup.parsers["swc-html"], "parse");
  const parseAngular = t.mock.method(markup.parsers["swc-angular"], "parse");
  for (const guests of [
    [html, markup],
    [markup, html],
  ]) {
    const plugins = [javascript, markdown, ...guests];
    const js = await prettier.format("html`<div>${a+b}</div><div>two</div>`", {
      parser: "swc",
      plugins,
    });
    assert.equal(js, "html`<div>${a + b}</div>\n  <div>two</div>`;\n");
    assert.equal(parseHtml.mock.callCount(), 1);

    await prettier.format(
      "@Component({template:`<p>{{x+1}}</p>`}) class C {}",
      {
        parser: "swc-ts",
        plugins,
      },
    );
    assert.equal(parseAngular.mock.callCount(), 1);

    const md = await prettier.format("```html\n<p   >x</p>\n```\n", {
      parser: "swc-markdown",
      plugins,
    });
    assert.equal(md, "```html\n<p>x</p>\n```\n");
    assert.equal(parseHtml.mock.callCount(), 2);
    parseHtml.mock.resetCalls();
    parseAngular.mock.resetCalls();
  }
});

test("passes outer substitutions through nested HTML templates", async () => {
  const source = "html`<script>const t=html\\`<i   >${outer}</i>\\`;</script>`";
  const options = {
    parser: "swc",
    plugins: [javascript, markup],
    htmlWhitespaceSensitivity: "ignore",
  };
  const output = await prettier.format(source, options);
  assert.equal(
    output,
    "html`\n  <script>\n    const t = html\\`\n      <i>${outer}</i>\n    \\`;\n  </script>\n`;\n",
  );
  assert.equal(await prettier.format(output, options), output);
});

test("leaves explicitly registered fence aliases with their own plugin", async (t) => {
  const parseHtml = t.mock.method(markup.parsers["swc-html"], "parse");
  const custom = {
    languages: [{ name: "Example", parsers: ["html"] }],
    parsers: html.parsers,
    printers: html.printers,
  };
  const output = await prettier.format("```example\n<p   >x</p>\n```\n", {
    parser: "swc-markdown",
    plugins: [markdown, markup, custom],
  });
  assert.equal(output, "```example\n<p>x</p>\n```\n");
  assert.equal(parseHtml.mock.callCount(), 0);
});
