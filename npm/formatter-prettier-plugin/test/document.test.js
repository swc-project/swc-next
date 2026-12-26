import assert from "node:assert/strict";
import test from "node:test";
import { encodeDoc, readDocument } from "@swc-next/protocol/document";
import { builders, printer } from "prettier/doc";
import { decodeDoc } from "../src-js/decode.js";

function alignment(width) {
  const nested = builders.indent([builders.line, "child"]);
  const group = builders.group(["parent", nested]);
  return encodeDoc(builders.align(width, group)).buffer;
}

// Native space-only scopes have the same payload as numeric alignments.
function spaces(width) {
  const buffer = alignment(width);
  readDocument(buffer, (view, start, end) => {
    if (view.getUint8(start) !== 6) return;
    view.setUint8(start, 30);
    view.setUint8(end - 1, 30);
  });
  return buffer;
}

function print(buffer, tabWidth) {
  const options = { tabWidth, useTabs: true };
  const { doc } = decodeDoc(buffer, options);
  const printAt = (printWidth) =>
    printer.printDocToString(doc, { ...options, printWidth }).formatted;
  assert.equal(printAt(80), "parent child");
  return printAt(8);
}

test("space-only scopes preserve their columns before a tab indent", () => {
  const level = spaces(0);
  assert.equal(print(level, 0), "parent\n \tchild");
  assert.equal(print(level, 2), "parent\n  \tchild");
  assert.equal(print(level, 4), "parent\n    \tchild");

  const fixed = spaces(3);
  assert.equal(print(fixed, 2), "parent\n   \tchild");
  assert.equal(print(fixed, 4), "parent\n   \tchild");

  assert.equal(print(alignment(3), 2), "parent\n\t\tchild");
  assert.throws(() => decodeDoc(spaces(65536)));
});
