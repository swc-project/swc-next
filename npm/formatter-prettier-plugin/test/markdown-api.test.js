import assert from "node:assert/strict";
import test from "node:test";
import { printDocBufferSync, printRange } from "@swc-next/formatter";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import { formatRange } from "@swc-next/formatter-prettier-plugin/markdown/native";
import { readDocument } from "@swc-next/protocol/document";
import * as binding from "../dist/binding.js";
import {
  decodeEmbeddedBlocks,
  formatMarkdownDocBuffer,
} from "../src-js/markdown/format.js";

function formatDocSync(source, options) {
  const doc = formatMarkdownDocBuffer(binding, source, options);
  const embeds = decodeEmbeddedBlocks(readDocument(doc).labelData, source);
  return { doc, embeds };
}

test("returns labeled documents and UTF-16 fence spans", () => {
  const source =
    "文😀\r\n\r\n```ts example\r\nconst café=1\r\n```\r\n\r\n~~~text\r\nλ\r\n~~~";
  const { doc, embeds } = formatDocSync(source, {
    proseWrap: "always",
  });
  assert(doc instanceof Uint8Array);
  assert.equal(new TextDecoder().decode(doc.subarray(0, 4)), "SWCD");
  const [{ template: tsTemplate, ...ts }, { template: textTemplate, ...text }] =
    embeds;
  assert.equal(embeds.length, 2);
  assert.equal(printDocBufferSync(tsTemplate), "```ts example\n\n```");
  assert.equal(printDocBufferSync(textTemplate), "```text\n\n```");
  assert.deepEqual(
    [ts, text],
    [
      {
        start: source.indexOf("```ts"),
        end: source.indexOf("```\r\n") + 3,
        language: "ts",
        meta: "example",
        body: "const café=1\n",
        blankLines: "unindented",
      },
      {
        start: source.indexOf("~~~text"),
        end: source.length,
        language: "text",
        meta: undefined,
        body: "λ\n",
        blankLines: "unindented",
      },
    ],
  );
});

test("forwards the MDX dialect and UTF-16 bounds for deferred blocks and ranges", () => {
  const source = "😀\r\n\r\n<My.View n={a+b}/>\r\n";
  const options = { dialect: "mdx" };
  const { doc, embeds } = formatDocSync(source, options);
  assert.ok(doc instanceof Uint8Array);
  const start = source.indexOf("<");
  const end = source.indexOf(">") + 1;
  assert.deepEqual(embeds, [
    {
      start,
      end,
      language: "mdx-jsx",
      mdx: true,
      body: source.slice(start, end),
    },
  ]);
  assert.deepEqual(formatDocSync(source).embeds, []);

  const offset = source.indexOf("a+b");
  const selected = formatRange(
    source,
    { start: offset, end: offset + 1 },
    options,
  );
  assert.deepEqual(printRange(source, selected), {
    start,
    end,
    replacement: "<My.View n={a + b} />",
  });
});

test("preserves the blank line policy of each deferred fence", () => {
  const source =
    "> [^x]:\n>     ```js\n>     first\n>     ```\n\n> ```js\n> second\n> ```\n";
  const { embeds } = formatDocSync(source);
  assert.equal(embeds[0].blankLines, "trimLiteral");
  assert.equal(embeds[1].blankLines, "trim");

  const indented = "[^x]:\n    ```js\n    first\n    \n    last\n    ```\n";
  assert.equal(formatDocSync(indented).embeds[0].blankLines, "preserve");
});

test("checks the bounds of deferred fence templates", () => {
  const source = "```js\n42\n```\n";
  const { doc } = formatDocSync(source);
  const [record] = readDocument(doc).labelData;
  assert.throws(() => decodeEmbeddedBlocks([record.subarray(0, -1)], source));
});

test("maps long fence prefixes and rejects offsets inside UTF-8 scalars", () => {
  const text = "a".repeat(8191);
  const prefix = text + "😀\n\n";
  const source = prefix + "~~~js\n42\n~~~\n";
  const { doc, embeds } = formatDocSync(source);
  assert.equal(embeds[0].start, prefix.length);

  const [record] = readDocument(doc).labelData;
  const split = new Uint8Array(record);
  new DataView(split.buffer).setUint32(4, text.length + 1, true);
  assert.throws(() => decodeEmbeddedBlocks([split], source));
});

test("validates Markdown options before invoking the binding", () => {
  assert.throws(() => formatDocSync(123), TypeError);
  assert.throws(() => formatDocSync("", { dialect: "unknown" }), TypeError);
  assert.throws(() => formatDocSync("", { proseWrap: "unknown" }), TypeError);
  assert.throws(() => formatDocSync("", { includeEmbeds: "off" }), TypeError);
});

test("keeps the printable fence info alongside decoded fields", () => {
  const source = "```js label&#10;日本\nbody\n```\n";
  const {
    embeds: [fence],
  } = formatDocSync(source);
  assert.equal(fence.language, "js");
  assert.equal(fence.meta, "label\n日本");
  assert.equal(fence.sourceInfo, "js label&#10;日本");

  const {
    embeds: [escaped],
  } = formatDocSync("```ab&#32;cd note=&amp;copy;\nbody\n```\n");
  assert.equal(escaped.language, "ab cd");
  assert.equal(escaped.meta, "note=&copy;");
  assert.equal(escaped.sourceInfo, "ab&#32;cd note=&amp;copy;");
});

test("indexes front matter and fences in the same document", () => {
  const source = "---\r\nname: 文😀\r\n...  \r\n\r\n```js\r\n42\r\n```\r\n";
  const { doc, embeds } = formatDocSync(source);
  const buffer = binding.formatMarkdownDocBufferSync(
    source,
    0,
    false,
    true,
    false,
  );
  assert.deepEqual(doc, buffer);
  assert.equal(new DataView(doc.buffer, doc.byteOffset).getUint32(4, true), 0);
  assert.equal(readDocument(doc).labelData.length, 2);
  assert.equal(
    printDocBufferSync(doc),
    "---\nname: 文😀\n...\n\n```js\n42\n```\n",
  );
  assert.deepEqual(embeds[0], {
    start: 0,
    end: source.indexOf("...") + 3,
    language: "yaml",
    body: "name: 文😀\n",
    opening: "---",
    closing: "...",
  });
  assert.equal(embeds[1].start, source.indexOf("```js"));

  const selected = formatMarkdownDocBuffer(
    binding,
    source,
    {},
    { start: 2, end: source.indexOf("42") + 1 },
    true,
  );
  const labels = readDocument(selected).labelData.slice(0, -1);
  assert.deepEqual(decodeEmbeddedBlocks(labels, source), embeds);

  const fallback = formatDocSync(source, { includeEmbeds: false });
  assert.deepEqual(fallback.embeds, []);
  assert.deepEqual(readDocument(fallback.doc).labelData, []);
  assert.equal(printDocBufferSync(fallback.doc), printDocBufferSync(doc));
});

test("omits the label table for plain Markdown", () => {
  const { doc, embeds } = formatDocSync("# title\n");
  const { stringPool, labelData } = readDocument(doc);
  assert.deepEqual(embeds, []);
  assert.deepEqual(labelData, []);
  assert.equal(
    stringPool.byteOffset + stringPool.byteLength,
    doc.byteOffset + doc.byteLength,
  );
  assert.equal(printDocBufferSync(doc), "# title\n");
});

test("the native Markdown entry exchanges UTF-16 bounds and selected Docs with the host", () => {
  const source = "\uFEFF#   before\r\n\r\n#   😀  \t\r\n\r\n";
  const half = source.indexOf("😀") + 1;
  const options = { lineEnding: "crlf" };
  const selected = formatRange(source, { start: half, end: half + 1 }, options);
  assert.ok(selected.docBuffer instanceof Uint8Array);
  const start = source.indexOf("#   😀");
  assert.deepEqual(printRange(source, selected, options), {
    start,
    end: half + 1,
    replacement: "# 😀",
  });
  assert.equal(formatRange(source, { start: half, end: half }), null);
  assert.throws(
    () => formatRange(source, { start: 0, end: source.length + 1 }),
    RangeError,
  );
});

test("native Markdown ranges forward embedded formatting options", () => {
  const source = "#   before\n\n```js\nconst answer=1\n```\n";
  const start = source.indexOf("answer");
  const range = { start, end: start + 1 };
  const edit = printRange(source, formatRange(source, range));
  assert.equal(edit.replacement, "```js\nconst answer = 1;\n```");
  assert.equal(
    printRange(source, formatRange(source, range, { includeEmbeds: false })),
    null,
  );
});

test("both Markdown parses wrap the source and the root embeds only selected blocks", async () => {
  const source =
    "---\nname: 文😀\n---\n\n```js\nselected\n```\n\n```js\noutside\n```\n";
  const parser = markdown.parsers["swc-markdown"];
  const printer = markdown.printers[parser.astFormat];
  const options = {
    rangeStart: 2,
    rangeEnd: source.indexOf("selected") + 1,
    tabWidth: 2,
    plugins: [javascript],
  };
  const root = parser.parse(source, options);
  assert.deepEqual(root, { type: parser.astFormat, source });
  assert.deepEqual(printer.getVisitorKeys(root), []);
  const { startNode, endNode } = printer.getRangeNodes([root], [root], options);
  const printable = source.slice(
    parser.locStart(startNode),
    parser.locEnd(endNode),
  );
  const innerOptions = {
    ...options,
    rangeStart: 0,
    rangeEnd: Infinity,
  };
  const inner = parser.parse(printable, innerOptions);
  assert.deepEqual(inner, { type: parser.astFormat, source: printable });
  const embed = printer.embed({ node: inner }, innerOptions);
  const guests = [];
  await embed((body, { parser }) => {
    guests.push([parser, body]);
    return body;
  });
  assert.deepEqual(guests, [
    ["yaml", "name: 文😀\n"],
    ["swc", "selected"],
  ]);
});

test("native Markdown ranges pass the output line ending to embedded JSX", () => {
  const options = { lineEnding: "crlf" };
  function format(source) {
    const range = { start: 0, end: source.length };
    const selected = formatRange(source, range, options);
    return printRange(source, selected, options);
  }

  const edit = format('```jsx\nconst x=<Box title="a\nb" />;\n```\n');
  assert.match(edit.replacement, /title="a&#10;b"/u);
  assert.equal(format(edit.replacement), null);
});
