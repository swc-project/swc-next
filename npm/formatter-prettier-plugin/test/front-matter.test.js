import assert from "node:assert/strict";
import test from "node:test";
import { readDocument } from "@swc-next/protocol/document";
import * as binding from "../dist/binding.js";
import { formatCssDoc } from "../src-js/css/format.js";
import { decodeBlocks } from "../src-js/embedded-records.js";
import { frontMatterCloser } from "../src-js/front-matter.js";
import { formatMarkdownDocBuffer } from "../src-js/markdown/format.js";
import { formatMarkupDoc } from "../src-js/markup/format.js";

function headerRecord(format, source) {
  const buffer = format(binding, source, {});
  const { labelData } = readDocument(buffer);
  assert.equal(labelData.length, 1);
  return labelData[0];
}

test("shares front matter records across document producers", () => {
  const source = "--- \tyml \r\nname: 文😀\r\n...  \r\n";
  const record = headerRecord(formatMarkdownDocBuffer, source);
  assert.deepEqual(headerRecord(formatCssDoc, source), record);
  assert.deepEqual(headerRecord(formatMarkupDoc, source), record);
  assert.deepEqual(decodeBlocks([record], source), [
    {
      start: 0,
      end: source.indexOf("...") + 3,
      language: "yaml",
      body: "name: 文😀\n",
      opening: "---yml",
      closing: "...",
    },
  ]);
});

test("matches the plugin's closing marker to the Rust header boundary", () => {
  function check(opening, closing) {
    const lines = [opening, "key", "...\t", closing, ""];
    const source = lines.join("\n");
    const pattern = frontMatterCloser(opening);
    const end = lines.slice(1).find((line) => pattern.test(line));
    const record = headerRecord(formatMarkupDoc, source);
    const [block] = decodeBlocks([record], source);
    assert.equal(block.closing, end.trimEnd());
    assert.equal(
      block.end,
      source.indexOf("\n" + end) + 1 + block.closing.length,
    );
  }

  check("---", "---");
  check("--- yml", "---");
  check("---toml", "---");
  check("+++", "+++");
  check("+++yaml", "+++");
});
