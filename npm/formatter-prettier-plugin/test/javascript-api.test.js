import assert from "node:assert/strict";
import test from "node:test";
import { printDocBufferSync } from "@swc-next/formatter";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import { encodeDoc } from "@swc-next/protocol/document";
import { encodeFormatterConfig } from "@swc-next/protocol/formatter";
import * as prettier from "prettier";
import { builders, printer, utils } from "prettier/doc";
import {
  formatJsDocBufferSync,
  formatJsRangeDocBufferSync,
} from "../dist/binding.js";
import { decodeDoc } from "../src-js/decode.js";
import { formatDocument, formatJsDoc } from "../src-js/javascript/format.js";
import { templateCallLayouts } from "../src-js/javascript/templates.js";

const formatDocBufferSync = (source, parser, options) =>
  formatJsDoc(formatJsDocBufferSync, source, parser, options);

const script = { sourceType: "script" };
const syntax = { semicolons: "as-needed", quoteStyle: "single" };

test("configuration objects cross the formatter binding", () => {
  const source = 'const text = "λ😀";';
  const buffer = formatDocBufferSync(source, script, syntax);
  assert.equal(printDocBufferSync(buffer), "const text = 'λ😀'\n");

  const defaults = formatDocBufferSync(source);
  const omitted = formatDocBufferSync(source, null, null);
  assert.deepEqual(defaults, omitted);

  const empty = formatDocBufferSync(source, {}, {});
  assert.deepEqual(defaults, empty);

  const typescript = formatDocBufferSync("let value: number;", { lang: "ts" });
  assert.equal(printDocBufferSync(typescript), "let value: number;\n");
});

test("short chain heads reflow from one document across tab widths", async () => {
  const source =
    'page.locator("#submit-button-long-selector").click({ timeout: 1000, force: true, noWaitAfter: true });';
  const buffer = formatDocBufferSync(source, script);
  for (const tabWidth of [2, 3, 4]) {
    const options = { printWidth: 80, tabWidth };
    const expected = await prettier.format(source, {
      ...options,
      parser: "babel",
    });
    const actual = await prettier.format(source, {
      ...options,
      parser: "swc",
      plugins: [javascript],
    });
    assert.equal(actual, expected);
    assert.equal(
      printDocBufferSync(buffer, { indentWidth: tabWidth }),
      expected,
    );
  }
});

test("invalid API options are rejected before formatting", () => {
  assert.throws(
    () => formatJsDoc(formatJsDocBufferSync, "", script, {}, 1),
    TypeError,
  );
  assert.throws(() => formatDocBufferSync(1), TypeError);
  assert.throws(() => formatDocBufferSync("", 1), TypeError);
  assert.throws(() => formatDocBufferSync("", script, []), TypeError);
  assert.throws(
    () => formatDocBufferSync("", script, { semicolons: false }),
    TypeError,
  );
  assert.throws(
    () => formatDocBufferSync("", script, { bracketSpacing: 1 }),
    TypeError,
  );
  assert.throws(
    () => formatDocBufferSync("", script, { quoteStyle: "invalid" }),
    TypeError,
  );
  assert.throws(
    () => formatDocBufferSync("", script, { objectWrap: true }),
    TypeError,
  );
  assert.throws(
    () =>
      formatDocBufferSync("", script, { experimentalOperatorPosition: "left" }),
    TypeError,
  );
  assert.throws(
    () => formatDocBufferSync("", script, { experimentalTernaries: "true" }),
    TypeError,
  );
});

test("older configuration buffers preserve their syntax options", () => {
  const source = 'const text = "hello";';
  const legacy = encodeFormatterConfig(syntax).subarray(0, 22);
  const buffer = formatJsDocBufferSync(source, 0, legacy, false, false);
  assert.deepEqual(buffer, formatDocBufferSync(source, null, syntax));
});

test("round-trips a native Doc inside a Prettier group", () => {
  const native = formatDocBufferSync("query(user).select().run();", script);
  const contents = decodeDoc(native).doc;
  const group = builders.group(contents, {
    expandedStates: ["unused", contents, "fallback"],
  });
  const { doc } = decodeDoc(encodeDoc(group).buffer);
  assert.deepEqual(doc.expandedStates, ["unused", doc.contents, "fallback"]);
  assert.equal(doc.expandedStates[1], doc.contents);

  const returned = encodeDoc(doc.contents).buffer;
  const options = { lineWidth: 20 };
  assert.equal(
    printDocBufferSync(returned, options),
    printDocBufferSync(native, options),
  );
});

test("reflows tuple indentation after a Prettier Doc round trip", () => {
  const source =
    "type X = [A, Ref<A, B> | AB extends null ? Result<K, V> : undefined];";
  const native = formatDocBufferSync(source, { lang: "ts" });
  const { doc } = decodeDoc(native);
  assert.equal(utils.willBreak(utils.stripTrailingHardline(doc)), false);
  const returned = encodeDoc(doc).buffer;
  const flat = encodeDoc(utils.removeLines(doc)).buffer;
  function printAt(printWidth) {
    const options = {
      lineWidth: printWidth,
      indentWidth: 2,
      indentStyle: "tab",
    };
    const output = printDocBufferSync(native, options);
    assert.equal(printDocBufferSync(returned, options), output);
    assert.equal(
      printer.printDocToString(doc, { printWidth, tabWidth: 2, useTabs: true })
        .formatted,
      output,
    );
    assert.equal(printDocBufferSync(flat, options), source + "\n");
    return output.split("\n");
  }
  assert.deepEqual(printAt(14).slice(2, 4), ["", "\t\t| Ref<"]);
  assert.equal(printAt(30)[2], "\tRef<A, B> | AB extends null");
});

test("reflows a shared tuple blank in a composed Prettier Doc", () => {
  const buffer = formatDocBufferSync(
    "type X = [A,\n\n  | A | B extends C ? D : E];",
    { lang: "ts" },
  );
  const { doc } = decodeDoc(buffer);
  const embedded = utils.stripTrailingHardline(doc);
  const pair = encodeDoc([doc, doc]).buffer;
  function printAt(printWidth) {
    const options = { lineWidth: printWidth, indentWidth: 2 };
    const output = printDocBufferSync(buffer, options);
    const prettierOptions = { printWidth, tabWidth: 2 };
    const repeated = printer.printDocToString(
      [doc, doc],
      prettierOptions,
    ).formatted;
    assert.equal(repeated, output + output);
    assert.equal(
      printer.printDocToString(embedded, prettierOptions).formatted,
      output.replace(/\n$/, ""),
    );
    assert.equal(printDocBufferSync(pair, options), repeated);
    return output;
  }
  assert.match(printAt(14), /A,\n\n    \| A\n    \| B/);
  assert.match(printAt(22), /A,\n\n  A \| B extends C/);
  assert.equal(printAt(80), "type X = [A, A | B extends C ? D : E];\n");
});

test("Prettier forwards JavaScript and TypeScript layout options", async () => {
  async function check(source, options) {
    const config = { printWidth: 30, ...options };
    const expected = await prettier.format(source, {
      parser: "typescript",
      ...config,
    });
    const defaults = await prettier.format(source, {
      parser: "typescript",
      printWidth: 30,
    });
    assert.notEqual(expected, defaults);
    const plugin = { parser: "swc-ts", plugins: [javascript], ...config };
    assert.equal(await prettier.format(source, plugin), expected);
    assert.equal(await prettier.format(expected, plugin), expected);
  }

  await check("const x = {\n  ready: true\n};", { objectWrap: "collapse" });
  await check("type Mix = FirstType & SecondType & ThirdType;", {
    experimentalOperatorPosition: "start",
  });
  await check("const x = first ? yes : second ? maybe : no;", {
    experimentalTernaries: true,
  });
  await check(
    "const x = firstCondition && secondCondition ? {\n ready: true\n} : fallback;",
    {
      objectWrap: "collapse",
      experimentalOperatorPosition: "start",
      experimentalTernaries: true,
    },
  );
});

test("source failures expose UTF-16 offsets without leaking error buffers", () => {
  const source = '"😀"; const = 1;';
  assert.throws(
    () => formatDocBufferSync(source),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.equal(source.slice(error.start, error.end), "=");
      assert.equal(error.loc, undefined);
      return true;
    },
  );
});

test("range binding selects complete statements at UTF-16 offsets", () => {
  const source = 'const text="😀";\nconst  xs=get();\n[0].forEach(log);';
  const start = source.indexOf("xs");
  const buffer = formatDocument(
    formatJsRangeDocBufferSync,
    source,
    script,
    syntax,
    start,
    start + 1,
    false,
    false,
  );
  assert.equal(printDocBufferSync(buffer), "const xs = get();");
});

test("template layout feedback distinguishes call ownership from guest breaks", async () => {
  const source = 'render("😀", md`Title`, { name });';
  const parser = javascript.parsers.swc;
  const swcPrinter = javascript.printers[parser.astFormat];
  const root = parser.parse(source, {});
  const { layouts, refineCalls } = await swcPrinter.preprocess(root, {});
  assert.equal(templateCallLayouts(layouts, [undefined]), undefined);
  assert.equal(templateCallLayouts(layouts, [["flat"]]), undefined);

  const decisions = templateCallLayouts(layouts, [
    ["a", builders.hardline, "b"],
  ]);
  const start = Buffer.byteLength(source.slice(0, source.indexOf("`")));
  assert.equal(decisions.length, 5);
  assert.equal(new DataView(decisions.buffer).getUint32(0, true), start);
  assert.equal(decisions[4], 2);
  assert.equal(refineCalls(decisions).embeds.length, 1);
  assert.throws(() => refineCalls(decisions.subarray(0, 4)));

  const chain = parser.parse("api.one(x).two(md`\n`);", {});
  const document = await swcPrinter.preprocess(chain, {});
  const inline = templateCallLayouts(document.layouts, ["``"]);
  assert.equal(inline[4], 1);
  assert.equal(document.refineCalls(inline).embeds.length, 1);
});

test("range records carry the host's Markdown layout decision", async () => {
  const source =
    "const a=1;\nshow(md`\n  ~~~\n    x\n  ~~~\n`, markdown`  Example:\n\n    x\n`, md`---\ntitle: A\n---\n`, md`  ----\n  text\n  ---\n`);";
  const parser = javascript.parsers.swc;
  const swcPrinter = javascript.printers[parser.astFormat];
  const start = source.indexOf("show");
  const options = { rangeStart: start, rangeEnd: start + 1, useTabs: true };
  const root = parser.parse(source, options);
  const { startNode } = swcPrinter.getRangeNodes([root], [root], options);
  const { embeds } = await swcPrinter.preprocess(startNode, options);
  assert.deepEqual(
    embeds.map((site) => site.margin),
    [
      { prefix: "  ", mode: "fixed" },
      { prefix: "", mode: "indent" },
      { prefix: "", mode: "frontMatter" },
      { prefix: "", mode: "verbatim" },
    ],
  );
});

test("both parser calls only wrap the source and print uses the requested range", async () => {
  const source = 'const text="😀";\nconst  xs=get();\n\t[0].forEach(log);\n\n';
  const parser = javascript.parsers.swc;
  const swcPrinter = javascript.printers[parser.astFormat];
  const start = source.indexOf("xs");
  const options = {
    rangeStart: start,
    rangeEnd: start + 1,
    semi: false,
  };
  const root = parser.parse(source, options);
  assert.deepEqual(root, { type: "SWCFMT", source, lang: "jsx" });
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
  const innerOptions = {
    ...options,
    rangeStart: 0,
    rangeEnd: Infinity,
  };
  const parsed = parser.parse(fragment, innerOptions);
  assert.deepEqual(parsed, { type: "SWCFMT", source: fragment, lang: "jsx" });
  const node = await swcPrinter.preprocess(parsed, innerOptions);
  const doc = swcPrinter.print({ node }, innerOptions);
  assert.equal(
    printer
      .printDocToString(doc, { printWidth: 80, tabWidth: 2 })
      .formatted.trimEnd(),
    fragment.replace("const  xs=get();", "const xs = get();"),
  );
});

async function rangeLayout(source) {
  const start = source.indexOf("first");
  const parser = javascript.parsers.swc;
  const plugin = javascript.printers[parser.astFormat];
  const options = {
    rangeStart: start,
    rangeEnd: start + 1,
    printWidth: 80,
    tabWidth: 4,
    useTabs: true,
    semi: true,
    trailingComma: "all",
  };
  const root = parser.parse(source, options);
  const { startNode, endNode } = plugin.getRangeNodes([root], [root], options);
  const from = parser.locStart(startNode);
  const to = parser.locEnd(endNode);
  assert.equal(from, 0);
  assert.equal(to, source.trimEnd().length);
  const inner = { ...options, rangeStart: 0, rangeEnd: Infinity };
  const parsed = parser.parse(source.slice(from, to), inner);
  const node = await plugin.preprocess(parsed, inner);
  const doc = plugin.print({ node }, inner);
  return (printWidth, useTabs = true) =>
    printer
      .printDocToString(doc, { ...inner, printWidth, useTabs })
      .formatted.trimEnd();
}

test("range indentation follows the printer on the first and subsequent lines", async () => {
  const indented = await rangeLayout(
    "function f( ){  \n \tcall(first,second);\n}",
  );
  assert.equal(
    indented(23),
    "function f( ){  \n\tcall(\n\t\tfirst,\n\t\tsecond,\n\t);\n}",
  );
  assert.equal(indented(24), "function f( ){  \n\tcall(first, second);\n}");
  assert.equal(
    indented(24, false),
    "function f( ){  \n    call(first, second);\n}",
  );

  const partial = await rangeLayout("function f(){\n\t call(first,second);\n}");
  assert.equal(partial(25), "function f(){\n\t call(first, second);\n}");

  const firstLine = await rangeLayout("\tcall(first,second);\nother( );");
  assert.equal(firstLine(20), "call(first, second);\nother( );");

  const inline = await rangeLayout("  foo( );\t\tcall(first,second);");
  assert.equal(inline(80), "  foo( );\t\tcall(first, second);");
});

test("printing reports syntax errors at the original UTF-16 location", async () => {
  const source = 'const a=1;\n"😀"; const = 2;';
  assert.equal(javascript.parsers.swc.parse(source).source, source);
  await assert.rejects(
    prettier.format(source, { parser: "swc", plugins: [javascript] }),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.deepEqual(error.loc, {
        start: { line: 2, column: 13 },
        end: { line: 2, column: 14 },
      });
      assert.equal(
        error.message,
        "Unexpected token '=' in binding pattern (2:13)",
      );
      return true;
    },
  );
});

test("Prettier's debug check accepts quote style changes", async () => {
  const options = { parser: "swc", plugins: [javascript] };
  const debug = { massage: true };
  const before = await prettier.__debug.parse(
    "const x = 'a';\n",
    options,
    debug,
  );
  const after = await prettier.__debug.parse(
    'const x = "a";\n',
    options,
    debug,
  );
  assert.deepEqual(before.ast, after.ast);
});
