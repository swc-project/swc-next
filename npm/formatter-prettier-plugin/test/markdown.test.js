import assert from "node:assert/strict";
import test, { describe } from "node:test";
import * as prettier from "prettier";
import { printers as builtinPrinters } from "prettier/plugins/estree";
import { builders, printer } from "prettier/doc";
import * as css from "@swc-next/formatter-prettier-plugin/css";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import * as markup from "@swc-next/formatter-prettier-plugin/markup";
import * as yaml from "@swc-next/formatter-prettier-plugin/yaml";
import { encodeDoc, readDocument } from "@swc-next/protocol/document";
import { decodeDoc } from "../src-js/decode.js";

const formatWithPlugin = (source, options = {}) =>
  prettier.format(source, {
    filepath: "readme.md",
    plugins: [markdown],
    ...options,
  });

// Keep Prettier's language registry and Markdown parent context. The one
// parser override also applies whenever a child requests Markdown.
const markdownWithPrettierGuests = {
  parsers: { markdown: markdown.parsers["swc-markdown"] },
  printers: markdown.printers,
};

const formatWithPrettierGuests = (source, options = {}) =>
  prettier.format(source, {
    filepath: "readme.md",
    ...options,
    parser: "markdown",
    plugins: [markdownWithPrettierGuests],
  });

function appendLabelData(buffer, ...records) {
  const length = records.reduce((size, record) => size + 4 + record.length, 4);
  const framed = new Uint8Array(buffer.length + 4 + length + 1).subarray(1);
  const view = new DataView(
    framed.buffer,
    framed.byteOffset,
    framed.byteLength,
  );
  framed.set(buffer);
  let offset = buffer.length;
  view.setUint32(offset, length, true);
  view.setUint32(offset + 4, records.length, true);
  offset += 8;
  for (const record of records) {
    view.setUint32(offset, record.length, true);
    offset += 4;
    framed.set(record, offset);
    offset += record.length;
  }
  return framed;
}

test("selects MDX by path or parser and forwards embedded formatting options", async () => {
  const source = "import X from 'x'\n\n<X n={1+2}/>\n";
  const options = { filepath: "page.mdx", plugins: [markdown], semi: false };
  const info = await prettier.getFileInfo(options.filepath, options);
  assert.equal(info.inferredParser, "swc-mdx");
  const expected = await prettier.format(source, {
    parser: "mdx",
    semi: false,
  });
  assert.equal(await formatWithPlugin(source, options), expected);
  assert.equal(
    await formatWithPlugin(source, { parser: "swc-mdx", semi: false }),
    expected,
  );
  assert.equal(
    await formatWithPlugin(source, {
      ...options,
      embeddedLanguageFormatting: "off",
    }),
    source,
  );
  assert.equal(await formatWithPlugin(source), source);
});

test("reads SWCD label records and retains external label identities", () => {
  const opaque = {};
  const symbol = Symbol();
  const shared = builders.label(opaque, "doc");
  const { buffer, labels } = encodeDoc([
    shared,
    shared,
    builders.label(symbol, "other"),
  ]);
  assert.deepEqual(readDocument(buffer).labelData, []);
  const { doc: decoded, labelData: external } = decodeDoc(
    buffer,
    undefined,
    labels,
  );
  assert.deepEqual(external, []);
  assert.equal(decoded[0].label, opaque);
  assert.equal(decoded[0], decoded[1]);
  assert.equal(decoded[2].label, symbol);

  const record = Uint8Array.of(255, 0);
  const empty = new Uint8Array();
  const framed = appendLabelData(buffer, record, empty);
  const { doc, labelData } = decodeDoc(framed);
  assert.deepEqual(labelData, [record, empty]);
  assert.equal(labelData[0].buffer, framed.buffer);
  assert.equal(labelData[0].byteOffset, framed.byteOffset + buffer.length + 12);
  assert.deepEqual(
    doc.map(({ label }) => label),
    [0, 0, 1],
  );
});

test("rejects malformed SWCD label tables and invalid label references", () => {
  const label = builders.label({}, "doc");
  const { buffer } = encodeDoc(label);
  const framed = appendLabelData(buffer, Uint8Array.of(7));
  for (let end = buffer.length + 1; end < framed.length; end++) {
    assert.throws(() => readDocument(framed.subarray(0, end)));
  }
  assert.throws(() => readDocument(appendLabelData(buffer)));

  const badLength = framed.slice();
  new DataView(badLength.buffer).setUint32(buffer.length + 8, 2, true);
  assert.throws(() => readDocument(badLength));

  const trailing = new Uint8Array(framed.length + 1);
  trailing.set(framed);
  new DataView(trailing.buffer).setUint32(
    buffer.length,
    trailing.length - buffer.length - 4,
    true,
  );
  assert.throws(() => decodeDoc(trailing));

  const twoLabels = encodeDoc([label, builders.label({}, "other")]).buffer;
  assert.throws(() => decodeDoc(appendLabelData(twoLabels, new Uint8Array())));
});

function probe(parse, print, embed) {
  return {
    languages: [
      {
        name: "Probe",
        aliases: ["example"],
        extensions: [".probe"],
        parsers: ["probe"],
      },
    ],
    parsers: {
      probe: {
        astFormat: "probe",
        locStart: () => 0,
        locEnd: (node) => node.text.length,
        parse(text, options) {
          parse?.(text, options);
          return { text };
        },
      },
    },
    printers: {
      probe: { print, embed, getVisitorKeys: () => [] },
    },
  };
}

test("Markdown routing is opt-in and composes TypeScript in a quote and list", async () => {
  assert.equal(javascript.parsers["swc-markdown"], undefined);
  const source =
    "\uFEFF# Café 😀\r\n\r\n> - ```ts example\r\n>   const answer:number=42\r\n>   ```\r\n";
  const options = {
    endOfLine: "auto",
    tabWidth: 4,
    printWidth: 32,
  };
  const result = await formatWithPrettierGuests(source, options);
  assert.equal(
    result,
    "\uFEFF# Café 😀\r\n\r\n> - ```ts example\r\n>   const answer: number = 42;\r\n>   ```\r\n",
  );
  assert.equal(await formatWithPrettierGuests(result, options), result);
});

test("Prettier's debug check accepts Markdown spacing changes", async () => {
  const source = "#   title\n";
  const options = { parser: "swc-markdown", plugins: [markdown] };
  const formatted = await prettier.format(source, options);
  assert.equal(formatted, "# title\n");
  const debug = { massage: true };
  const before = await prettier.__debug.parse(source, options, debug);
  const after = await prettier.__debug.parse(formatted, options, debug);
  assert.deepEqual(before.ast, after.ast);
});

test("keeps the comment with the initializer in a JavaScript fence", async () => {
  const source = "```js\nfor (var x = // note\n(a in b) in xs) f(x);\n```\n";
  const result = await formatWithPlugin(source, {
    plugins: [markdown, javascript],
  });
  assert.equal(
    result,
    "```js\nfor (var x = // note\n  (a in b) in xs)\n  f(x);\n```\n",
  );
});

test("TypeScript and TSX use distinct virtual filenames", async () => {
  const source =
    "```ts\nconst id=<T,>(value:T)=>value\n```\n\n```tsx\nconst id=<T,>(value:T)=>value\n```\n";
  assert.equal(
    await formatWithPrettierGuests(source),
    "```ts\nconst id = <T>(value: T) => value;\n```\n\n```tsx\nconst id = <T,>(value: T) => value;\n```\n",
  );
});

test("passes Markdown and MDX context to the SWC JavaScript printer", async () => {
  const source = "```tsx\n<Button/>\n```\n";
  const aliases = {
    parsers: {
      "custom-Markdown-parser": markdown.parsers["swc-markdown"],
      "custom-MDX-parser": markdown.parsers["swc-mdx"],
    },
  };
  const plugins = [markdown, aliases, javascript];
  for (const parser of [
    "markdown",
    "mdx",
    "swc-markdown",
    "swc-mdx",
    ...Object.keys(aliases.parsers),
  ]) {
    for (const semi of [true, false]) {
      const options = { parser, plugins, semi };
      const output = await prettier.format(source, options);
      assert.equal(output, "```tsx\n<Button />\n```\n");
      assert.equal(await prettier.format(output, options), output);
    }
  }
  const standalone = await prettier.format("<Button/>", {
    parser: "swc-tsx",
    plugins,
  });
  assert.equal(standalone, "<Button />;\n");
});

test("keeps MDX block boundaries when flattening embedded JSX", async () => {
  const options = {
    parser: "swc-mdx",
    printWidth: 10,
    useTabs: true,
    tabWidth: 4,
  };
  // The spaces on both sides of the multiline element must break even
  // when the embedded printer keeps its text child on one line.
  const source = "<C/> <A>\n<B>hello world</B>\n</A> <D/>\nnext";
  const output = await formatWithPlugin(source, options);
  assert.equal(output, "<C />\n<A>\n\t<B>hello world</B>\n</A>\n<D />\nnext\n");
  assert.equal(await formatWithPlugin(output, options), output);
});

test("MDX delegates JSX fences to the registered guest", async () => {
  const child = probe(undefined, () => "custom");
  child.languages[0].extensions = [".jsx"];
  const options = { filepath: "page.mdx", plugins: [markdown, child] };
  const output = await prettier.format("```jsx\n<Button/>\n```\n", options);
  assert.equal(output, "```jsx\ncustom\n```\n");
});

test("keeps the opening fence on one line when replacing the guest Doc", async () => {
  const source = "```j&#115; flags&#10;note\nconst n=1\n```\n";
  const formatted = await formatWithPrettierGuests(source);
  assert.equal(formatted, "```j&#115; flags&#10;note\nconst n = 1;\n```\n");
  assert.equal(await formatWithPrettierGuests(formatted), formatted);
  assert.equal(
    await formatWithPrettierGuests(source, {
      embeddedLanguageFormatting: "off",
    }),
    source,
  );
});

test("keeps the MDX container margin when replacing JSX in a list", async () => {
  const guest = probe(undefined, () => [
    '<Box title="one\ntwo',
    builders.dedentToRoot(builders.literalline),
    'three" />',
  ]);
  guest.parsers.__js_expression = guest.parsers.probe;
  const options = {
    parser: "swc-mdx",
    plugins: [markdown, guest],
    tabWidth: 4,
  };
  const source = "> - intro\n>   <Box/>\n";
  const expected = '> - intro\n>     <Box title="one\n>   two\n>   three" />\n';
  assert.equal(await formatWithPlugin(source, options), expected);
  assert.equal(await formatWithPlugin(expected, options), expected);
});

test("retains container prefixes on literal lines in embedded documents", async () => {
  const empty = "> ```js\n> ```\n\nNext.\n";
  assert.equal(await formatWithPlugin(empty), empty);

  const blank = "> ```js\n>\n> ```\n";
  assert.equal(await formatWithPlugin(blank), blank);

  const scalar = "```yaml\nmessage:   |+\n  hello\n```\n";
  const expectedScalar = "```yaml\nmessage: |+\n  hello\n```\n";
  assert.equal(await formatWithPlugin(scalar), expectedScalar);
  assert.equal(await formatWithPrettierGuests(scalar), expectedScalar);

  const comment = "> ```yaml\n> a: 1\n> # comment\n>\n> ```\n";
  assert.equal(await formatWithPlugin(comment), comment);
  assert.equal(
    await formatWithPlugin(comment, { plugins: [markdown, yaml] }),
    comment,
  );

  const quoted = "> ```yaml\n> message: |+\n>   value\n>\n> ```\n";
  assert.equal(await formatWithPrettierGuests(quoted), quoted);

  const root = "```yaml\nmessage: |+\n  value\n\n```\n";
  assert.equal(await formatWithPrettierGuests(root), root);

  const footnote = "[^x]:\n    ```js\n    const t=`one\n\n    two`;\n    ```\n";
  const options = { plugins: [markdown, javascript] };
  const formatted = await formatWithPlugin(footnote, options);
  assert.equal(
    formatted,
    "[^x]:\n    ```js\n    const t = `one\n\n    two`;\n    ```\n",
  );
  assert.equal(await formatWithPlugin(footnote), formatted);
  assert.equal(await formatWithPlugin(formatted, options), formatted);

  const nested =
    "> [^x]:\n>     ```js\n>     const a=1\n>     \n>     const b=2\n>     ```\n";
  const expected =
    "> [^x]:\n>     ```js\n>     const a = 1;\n>     \n>     const b = 2;\n>     ```\n";
  assert.equal(await formatWithPlugin(nested, options), expected);
  assert.equal(await formatWithPlugin(expected, options), expected);

  const indented =
    "[^x]:\n    ```yaml\n    x: 1\n    \n    msg: |-\n      hi\n    # next\n    ```\n";
  assert.equal(
    await formatWithPlugin(indented, { plugins: [markdown, yaml] }),
    indented,
  );

  const narrow = "> ```js\n> const a=1\n>\n> const t=`one\n>\n> two`\n> ```\n";
  assert.equal(
    await formatWithPlugin(narrow, { ...options, printWidth: 1 }),
    "> ```js\n> const a = 1;\n>\n> const t = `one\n> \n> two`;\n> ```\n",
  );
});

test("passes a complete front matter document to the guest", async () => {
  const marker = "---\n  ---\n---\n\n# Title\n";
  assert.equal(await formatWithPrettierGuests(marker), marker);

  const sequence = "---\n  - a\n  - b\n---\n";
  assert.equal(
    await formatWithPrettierGuests(sequence),
    "---\n- a\n- b\n---\n",
  );

  const scalar = "---\nmessage: |+\n  value  \n\n---\n";
  assert.equal(await formatWithPrettierGuests(scalar), scalar);
  const options = { plugins: [markdown, yaml] };
  assert.equal(await formatWithPlugin(scalar, options), scalar);

  const dots = '---\ntitle:    "Loading..."\n---\n';
  assert.equal(await formatWithPrettierGuests(dots), dots);
  assert.equal(await formatWithPlugin(dots, options), dots);

  const quoted =
    "> [^n]:\n>     ```yaml\n>     message: |+\n>       value  \n>     \n>     ```\n";
  assert.equal(await formatWithPlugin(quoted, options), quoted);
});

test("resolves Angular fences and honors explicitly registered languages", async () => {
  const source =
    "```angular-ts\ninterface Example{value:string}\n```\n\n```angular-html\n@if (ready) {<div>ready</div>}\n```\n";
  assert.equal(
    await formatWithPrettierGuests(source),
    await prettier.format(source, { parser: "markdown" }),
  );

  const child = probe(undefined, () => "custom");
  child.languages = ["angular-ts", "angular-html"].map((name) => ({
    ...child.languages[0],
    name,
  }));
  assert.equal(
    await formatWithPlugin(source, { plugins: [markdown, child] }),
    "```angular-ts\ncustom\n```\n\n```angular-html\ncustom\n```\n",
  );
});

test("matches fence languages case-sensitively like Prettier", async () => {
  const capitalized = "```Javascript\nvar a = 1\n```\n";
  assert.equal(await formatWithPrettierGuests(capitalized), capitalized);

  const upperAlias = "```JS\nvar a = 1\n```\n";
  assert.equal(await formatWithPrettierGuests(upperAlias), upperAlias);

  const lowercase = "```javascript\nvar a = 1\n```\n";
  assert.equal(
    await formatWithPrettierGuests(lowercase),
    "```javascript\nvar a = 1;\n```\n",
  );

  const angularTs = "```ANGULAR-TS\nlet a:number=1\n```\n";
  assert.equal(await formatWithPrettierGuests(angularTs), angularTs);

  const angularHtml = "```ANGULAR-HTML\n@if (ready) {<div>ready</div>}\n```\n";
  assert.equal(await formatWithPrettierGuests(angularHtml), angularHtml);

  const filename = "```readme\n*  a\n```\n";
  assert.equal(await formatWithPrettierGuests(filename), filename);

  const alias = '```LWC\n<div   class="a"></div>\n```\n';
  assert.equal(
    await formatWithPrettierGuests(alias),
    '```LWC\n<div class="a"></div>\n```\n',
  );

  const extension = '```JSON-tmLanguage\n{"a":1}\n```\n';
  assert.equal(
    await formatWithPrettierGuests(extension),
    '```JSON-tmLanguage\n{ "a": 1 }\n```\n',
  );
});

test("routes an alias to the loaded plugin and replaces its empty Doc", async () => {
  const child = probe(
    (text, options) => {
      assert.equal(text, "old body");
      assert.equal(options.filepath, "embedded.probe");
    },
    () => "",
  );
  assert.equal(
    await formatWithPlugin("```example\nold body\n```\n", {
      plugins: [markdown, child],
    }),
    "```example\n\n```\n",
  );
});

test("preserves fallback fences when the guest is ignored, disabled, unknown, or fails", async () => {
  let calls = 0;
  const child = probe(
    () => {
      calls++;
      throw new Error("guest parse failed");
    },
    () => "unreachable",
  );
  const options = { plugins: [markdown, child] };
  const source = "```example\nold  body\n```\n";
  const disabled = { ...options, embeddedLanguageFormatting: "off" };
  assert.equal(await formatWithPlugin(source, disabled), source);
  assert.equal(
    await formatWithPlugin("<!-- prettier-ignore -->\n\n" + source, options),
    "<!-- prettier-ignore -->\n" + source,
  );
  const unknown = "```unregistered-guest\nold  body\n```\n";
  assert.equal(await formatWithPlugin(unknown, options), unknown);
  const cursor = unknown.indexOf("body");
  const { formatted, cursorOffset } = await prettier.formatWithCursor(unknown, {
    ...options,
    parser: "swc-markdown",
    cursorOffset: cursor,
  });
  assert.equal(formatted, unknown);
  assert.equal(cursorOffset, cursor);
  assert.equal(calls, 0);
  assert.equal(await formatWithPlugin(source, options), source);
  assert.equal(calls, 1);
});

test("chooses delimiters from the guest Doc and the fence info", async () => {
  const child = probe(undefined, ({ node }) =>
    node.text === "collision"
      ? builders.group(["``", builders.ifBreak("`", "x"), "`"], {
          shouldBreak: true,
        })
      : "replacement",
  );
  const options = { plugins: [markdown, child] };
  assert.equal(
    await formatWithPlugin("```probe\ncollision\n```\n", options),
    "`````probe\n````\n`````\n",
  );
  const shortened = await formatWithPlugin(
    "``````probe\nold\n``````\n",
    options,
  );
  assert.equal(shortened, "```probe\nreplacement\n```\n");
  assert.equal(await formatWithPlugin(shortened, options), shortened);
  assert.equal(
    await formatWithPlugin("~~~probe ticks=`value`\nold\n~~~\n", options),
    "~~~probe ticks=`value`\nreplacement\n~~~\n",
  );
});

test("sizes nested Markdown fences from the printed code spans", async () => {
  const source = "~~~md\n``a`b`` ``c`d``\n~~~\n";
  const options = { proseWrap: "always" };
  const printed = await formatWithPrettierGuests(source, options);
  assert.equal(printed, "```md\n``a`b`` ``c`d``\n```\n");
  assert.equal(await formatWithPrettierGuests(printed, options), printed);
});

async function renderProbe(child, printWidth, source = "```probe\nold\n```\n") {
  const options = {
    parser: "swc-markdown",
    plugins: [markdown, child],
    printWidth,
    tabWidth: 2,
    endOfLine: "lf",
  };
  const doc = await prettier.__debug.printToDoc(source, options);
  return (width) =>
    printer.printDocToString(doc, { ...options, printWidth: width }).formatted;
}

test("closes YAML documents outside every guest layout", async () => {
  function guest(doc) {
    const child = probe(undefined, () => [doc, builders.hardline]);
    child.languages[0].name = "YAML";
    child.languages[0].parsers = ["yaml"];
    child.parsers.yaml = child.parsers.probe;
    return child;
  }

  const source = "```yaml\na: 1\n```\n\nAfter.\n";
  const line = builders.hardlineWithoutBreakParent;
  const conditional = guest(
    builders.group(["a: 2", builders.ifBreak(line, "")]),
  );
  const print = await renderProbe(conditional, 80, source);
  assert.equal(print(80), source);
  assert.equal(print(2), source);

  const header = "---\na: 1\n---\n\nAfter.\n";
  const matter = await renderProbe(conditional, 80, header);
  assert.equal(matter(80), header);

  const expanded = guest(
    builders.conditionalGroup([["a: 2", line], "a: 2"], { shouldBreak: true }),
  );
  assert.equal((await renderProbe(expanded, 80, source))(80), source);

  const consistent = guest(
    builders.group(["a: 2", builders.ifBreak(" # note", "")]),
  );
  const format = await renderProbe(consistent, 80, source);
  assert.equal(format(80), "```yaml\na: 2\n```\n\nAfter.\n");
});

test("keeps an asynchronous guest reflowable when it has no fence marker", async () => {
  const child = probe(
    undefined,
    () => "fallback",
    () => async () => builders.group(["before", builders.line, "after"]),
  );
  const print = await renderProbe(child, 80);
  assert.equal(print(80), "```probe\nbefore after\n```\n");
  assert.equal(print(10), "```probe\nbefore\nafter\n```\n");
});

test("sizes both delimiters for every guest layout", async () => {
  const widths = [];
  const child = probe(
    (_, options) => widths.push(options.printWidth),
    () => "fallback",
    () => async () =>
      builders.group([
        "before",
        builders.line,
        builders.ifBreak("````", "ok"),
        builders.line,
        "after",
      ]),
  );
  const wide = await renderProbe(child, 16);
  const narrow = await renderProbe(child, 10);
  for (const print of [wide, narrow]) {
    assert.equal(print(80), "`````probe\nbefore ok after\n`````\n");
    assert.equal(print(10), "`````probe\nbefore\n````\nafter\n`````\n");
  }

  const quote = "> ```probe\n> old\n> ```\n";
  const quoted = await renderProbe(child, 16, quote);
  assert.equal(
    quoted(16),
    "> `````probe\n> before\n> ````\n> after\n> `````\n",
  );
  assert.equal(quoted(80), "> `````probe\n> before ok after\n> `````\n");
  assert.deepEqual(widths, [16, 10, 16]);
});

test("shares front matter routing and fallback across file plugins", async () => {
  const documents = [];
  const toml = probe(
    (source) => documents.push(source),
    () => "count = 1",
  );
  toml.languages[0].name = "TOML";
  const unsafe = probe(undefined, () => ['title = """a\n+', '++\nb"""']);
  unsafe.languages[0].name = "TOML";

  const source = "+++\ncount=1\n+++\n";
  const multiline = '+++\ntitle="a\\n+++\\nb"\n+++\n';
  const plugins = [css, markup, markdown];
  for (const parser of ["swc-css", "swc-html", "swc-markdown"]) {
    const options = { parser, plugins: [...plugins, toml] };
    assert.equal(
      await prettier.format(source, options),
      "+++\ncount = 1\n+++\n",
    );
    assert.equal(await prettier.format(source, { parser, plugins }), source);
    assert.equal(
      await prettier.format(source, {
        ...options,
        embeddedLanguageFormatting: "off",
      }),
      source,
    );
    const collision = { parser, plugins: [...plugins, unsafe] };
    const output = await prettier.format(multiline, collision);
    assert.equal(output, multiline);
    assert.equal(await prettier.format(output, collision), output);
  }
  assert.deepEqual(documents, ["count=1\n", "count=1\n", "count=1\n"]);
});

test("retains responsive front matter and guards every closing delimiter", async () => {
  const child = probe(undefined, () =>
    builders.group(["first", builders.line, "second"]),
  );
  child.languages[0].name = "toml";
  const matter = await renderProbe(child, 80, "+++\nbody\n+++\n");
  assert.equal(matter(80), "+++\nfirst second\n+++\n");
  assert.equal(matter(7), "+++\nfirst\nsecond\n+++\n");

  const unsafe = probe(undefined, () =>
    builders.group([
      "first",
      builders.line,
      builders.ifBreak(["+", "++"], "ok"),
    ]),
  );
  unsafe.languages[0].name = "toml";
  const source = "+++\nbody\n+++\n";
  const fallback = await renderProbe(unsafe, 80, source);
  assert.equal(fallback(80), source);
  assert.equal(fallback(7), source);

  const quoted = probe(undefined, () => "title = '+++'");
  quoted.languages[0].name = "toml";
  const preserved = await renderProbe(quoted, 80, source);
  assert.equal(preserved(80), source);

  const trimmed = probe(undefined, () => ["title = '+ ", builders.trim, "++'"]);
  trimmed.languages[0].name = "toml";
  const joined = await renderProbe(trimmed, 80, source);
  assert.equal(joined(80), source);

  const other = probe(undefined, () => "title = '---...'");
  other.languages[0].name = "toml";
  const safe = await renderProbe(other, 80, source);
  assert.equal(safe(80), "+++\ntitle = '---...'\n+++\n");
});

test("separates source and generated blank lines in quoted footnotes", async () => {
  const nested = probe(undefined, () => [
    builders.group(["first", builders.line, "second", builders.ifBreak(",")]),
    builders.indent([builders.hardline, builders.hardline, "last"]),
  ]);
  const quote = "> [^n]:\n>     ```probe\n>     old\n>     ```\n";
  const footnote = await renderProbe(nested, 80, quote);
  assert.equal(
    footnote(80),
    "> [^n]:\n>     ```probe\n>     first second\n>\n>       last\n>     ```\n",
  );
  assert.equal(
    footnote(12),
    "> [^n]:\n>     ```probe\n>     first\n>     second,\n>\n>       last\n>     ```\n",
  );

  const original =
    "> [^n]:\n>     ```probe\n>     a\n>     \n>     b\n>     ```\n";
  const retained = await renderProbe(nested, 80, original);
  assert.equal(
    retained(80),
    "> [^n]:\n>     ```probe\n>     first second\n>     \n>       last\n>     ```\n",
  );
  assert.equal(
    retained(12),
    "> [^n]:\n>     ```probe\n>     first\n>     second,\n>     \n>       last\n>     ```\n",
  );

  const variable = probe(undefined, () => [
    "first",
    builders.ifBreak(builders.hardline),
    builders.hardline,
    builders.hardline,
    "last",
  ]);
  const fallback = await renderProbe(variable, 80, original);
  assert.equal(fallback(80), original);
});

test("measures runs across shared fragments and empty soft lines", async () => {
  const fragment = ["`", builders.softline, "`"];
  const child = probe(undefined, () => builders.group([fragment, fragment]));
  const print = await renderProbe(child, 80);
  assert.equal(print(80), "`````probe\n````\n`````\n");
  assert.equal(print(3), "`````probe\n`\n``\n`\n`````\n");
});

test("protects adjacent markers when a guest skips a named condition", async () => {
  const groupId = Symbol();
  const child = probe(undefined, () => [
    "~~",
    builders.ifBreak("x", "y", { groupId }),
    "~~",
    builders.hardline,
    "after",
  ]);
  const output = await formatWithPlugin("~~~probe `flag`\nold\n~~~\n", {
    plugins: [markdown, child],
  });
  assert.equal(output, "~~~~~probe `flag`\n~~~~\nafter\n~~~~~\n");
});

test("measures line suffixes independently inside a guest", async () => {
  const child = probe(undefined, () => [
    "first",
    builders.lineSuffix(" // `one`"),
    builders.hardline,
    "second",
    builders.lineSuffix(" // `two`"),
    builders.hardline,
    "third",
    builders.lineSuffix(" // `three`"),
  ]);
  const options = { plugins: [markdown, child] };
  const result = await formatWithPlugin("```probe\nold\n```\n", options);
  assert.equal(
    result,
    "```probe\nfirst // `one`\nsecond // `two`\nthird // `three`\n```\n",
  );
});

test("separates a tilde opener from tilde-prefixed info", async () => {
  const source = "~~~ ~foo `flag`\nbody\n~~~\n\nafter\n";
  assert.equal(await formatWithPlugin(source), source);

  const child = probe(undefined, () => "formatted");
  child.languages[0].aliases.push("~foo");
  const options = { plugins: [markdown, child] };
  const formatted = await formatWithPlugin(source, options);
  assert.equal(formatted, "~~~ ~foo `flag`\nformatted\n~~~\n\nafter\n");
  assert.equal(await formatWithPlugin(formatted, options), formatted);

  const control = "~~~ ~foo flag\nbody\n~~~\n";
  assert.equal(
    await formatWithPlugin(control, options),
    "```~foo flag\nformatted\n```\n",
  );
});

test("shares the host's width and indentation with the child formatter", async () => {
  const source =
    "alpha beta gamma delta epsilon zeta\n\n```js\nif (ready) { run() }\n```\n";
  assert.equal(
    await formatWithPrettierGuests(source, {
      proseWrap: "always",
      printWidth: 20,
      tabWidth: 4,
      useTabs: true,
    }),
    "alpha beta gamma\ndelta epsilon zeta\n\n```js\nif (ready) {\n\trun();\n}\n```\n",
  );
  assert.equal(
    await formatWithPrettierGuests('[link](target "title")\n', {
      singleQuote: true,
    }),
    "[link](target 'title')\n",
  );
});

test("bounds nested Markdown reentry through another plugin", async () => {
  let calls = 0;
  const source = "```probe\nnested\n```\n";
  const child = probe(
    () => {
      if (++calls > 8) throw new Error("depth budget was lost");
    },
    () => "",
    () => (textToDoc) => textToDoc(source, { parser: "swc-markdown" }),
  );
  const result = await formatWithPlugin(source, { plugins: [markdown, child] });
  assert.equal(calls, 8);
  assert(result.includes("\nnested\n"));
});

const rangeHost = process.env.SWC_PRETTIER_RANGE_HOST;
const rangePrettier = rangeHost ? await import(rangeHost) : prettier;

describe(
  "Markdown range formatting",
  {
    skip:
      !rangeHost &&
      !builtinPrinters.estree.getRangeNodes &&
      "requires Prettier's getRangeNodes hook",
  },
  () => {
    const options = {
      parser: "swc-markdown",
      plugins: [markdown],
      endOfLine: "auto",
    };

    test("concurrent selections preserve the surrounding text, EOF whitespace and cursor", async () => {
      const source = "\uFEFF#   first\r\n\r\n#   😀  \t\r\n\r\n";
      const half = source.indexOf("😀") + 1;
      const [heading, emoji, empty] = await Promise.all([
        rangePrettier.format(source, { ...options, rangeEnd: 4 }),
        rangePrettier.formatWithCursor(source, {
          ...options,
          rangeStart: half,
          rangeEnd: half + 1,
          cursorOffset: source.length - 2,
        }),
        rangePrettier.format(source, {
          ...options,
          rangeStart: half,
          rangeEnd: half,
        }),
      ]);
      assert.equal(heading, source.replace("#   first", "# first"));
      assert.equal(emoji.formatted, source.replace("#   😀", "# 😀"));
      assert.equal(emoji.cursorOffset, emoji.formatted.length - 2);
      assert.equal(empty, source);
    });

    test("selects complete containers and dispatches only their embedded guests", async () => {
      const source =
        "```example\nfirst\n```\n\n> +   ```example\n>     second\n>     ```\n\n#   after";
      const seen = [];
      const guest = probe(
        (text) => seen.push(text),
        () => "formatted",
      );
      const start = source.indexOf("second");
      const output = await rangePrettier.format(source, {
        ...options,
        plugins: [markdown, guest],
        rangeStart: start,
        rangeEnd: start + 1,
      });
      assert.deepEqual(seen, ["second"]);
      assert.equal(
        output,
        "```example\nfirst\n```\n\n> - ```example\n>   formatted\n>   ```\n\n#   after",
      );
    });

    test("tracks the cursor in the selected one of two identical JS fences", async () => {
      const fence = "```js\nconst  value=1\n```\n";
      const source = fence + "\n" + fence;
      const start = source.lastIndexOf("value");
      const { formatted, cursorOffset } = await rangePrettier.formatWithCursor(
        source,
        {
          ...options,
          plugins: [markdown, javascript],
          rangeStart: start,
          rangeEnd: start + 1,
          cursorOffset: start + 2,
        },
      );
      assert.equal(
        formatted,
        fence + "\n" + fence.replace("const  value=1", "const value = 1;"),
      );
      assert.equal(cursorOffset, formatted.lastIndexOf("value") + 2);
    });
  },
);
