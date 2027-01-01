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

// Build native-only instructions without requiring a version-matched binding.
const word = (n) => [n & 255, (n >>> 8) & 255, (n >>> 16) & 255, n >>> 24];
const text = (start, length = 1) => [0, ...word(start), ...word(length)];

function document(pool, ...fragments) {
  const utf8 = new TextEncoder();
  const strings = utf8.encode(pool);
  return Uint8Array.of(
    ...utf8.encode("SWCD"),
    ...word(0),
    ...word(fragments.length),
    ...word(strings.length),
    ...fragments.flatMap((ops) => [...word(ops.length), ...ops]),
    ...strings,
  );
}

test("text references identify byte ranges within the string pool", () => {
  const buffer = document("abé", [...text(0, 2), ...text(0, 4), ...text(2, 2)]);
  assert.deepEqual(decodeDoc(buffer).doc, ["ab", "abé", "é"]);

  const markers = document("\uFEFF\uFFFD", text(0, 6));
  assert.equal(decodeDoc(markers).doc, "\uFEFF\uFFFD");

  const unused = document("ab?", text(0, 2));
  unused[unused.length - 1] = 0xff;
  assert.equal(decodeDoc(unused).doc, "ab");

  assert.throws(() => decodeDoc(document("é", text(0))));
  assert.throws(() => decodeDoc(document("é", text(1))));
  assert.throws(() => decodeDoc(document("a", text(1))));
});

test("fragments reject cycles and keep fill entries inside fills", () => {
  const self = document("", [9, ...word(0)]);
  assert.throws(() => decodeDoc(self));

  const entry = [12, ...text(0), 17, 12];
  const separator = [12, 2, 0, 17, 12];
  const entries = [9, ...word(2), ...separator, 9, ...word(2)];
  const ref = [9, ...word(1)];
  const fill = document("x", [11, ...ref, 17, 11], entries, entry);
  assert.deepEqual(
    decodeDoc(fill).doc,
    builders.fill(["x", builders.line, "x"]),
  );

  const pair = [12, ...text(0), ...text(1), 17, 12];
  const single = document("xy", [11, ...pair, 17, 11]);
  assert.deepEqual(decodeDoc(single).doc, builders.fill([["x", "y"]]));

  const mixed = document(
    "xy",
    [11, ...pair, ...separator, ...ref, 17, 11],
    entry,
  );
  assert.deepEqual(
    decodeDoc(mixed).doc,
    builders.fill([["x", "y"], builders.line, "x"]),
  );

  const indent = document("x", [4, ...ref, 17, 4], entries, entry);
  assert.throws(() => decodeDoc(indent));
});

function choice(min, max) {
  const branch = [31, min, max, ...word(1), ...word(2)];
  return document("yn", branch, text(0), text(1));
}

test("indentation choices select one branch at the Prettier boundary", () => {
  const width = choice(2, 4);
  assert.equal(decodeDoc(width, { tabWidth: 1 }).doc, "n");
  assert.equal(decodeDoc(width, { tabWidth: 2 }).doc, "y");
  assert.equal(decodeDoc(width, { tabWidth: 4 }).doc, "y");
  assert.equal(decodeDoc(width, { tabWidth: 5 }).doc, "n");
  assert.equal(decodeDoc(choice(0, 0), { tabWidth: 0 }).doc, "y");

  // Only the wider indent requests a break in the enclosing group.
  const branch = [31, 0, 2, ...word(1), ...word(2)];
  const group = [3, 0, ...word(0), ...text(0), 2, 0, ...branch, 17, 3];
  const buffer = document("xy", group, text(1), [16, ...text(1)]);
  assert.equal(render(buffer, 2), "x y");
  assert.equal(render(buffer, 4), "x\ny");
});

test("unused indentation branches do not trigger a layout trial", () => {
  const branch = [31, 4, 64, ...word(1), ...word(2)];
  const measured = [36, ...word(1), ...word(1), ...word(1), ...word(3)];
  const buffer = document(
    "yn",
    [28, ...branch, 28],
    text(0),
    measured,
    text(1),
  );
  const { doc } = decodeDoc(buffer, {
    tabWidth: 4,
    get printWidth() {
      assert.fail("measured a discarded branch");
    },
  });
  assert.equal(
    printer.printDocToString(doc, { printWidth: 80 }).cursorNodeText,
    "y",
  );
  assert.equal(render(buffer, 2), "n");
});

test("measured choices preserve document cursors and ignore unused groups", () => {
  const choice = (id) => [36, ...word(1), ...word(id), ...word(1), ...word(2)];
  const group = [3, 0, ...word(1), ...text(2), 2, 0, ...text(3), 17, 3];
  const root = [28, ...choice(1), ...choice(2), 28, ...group];
  const buffer = document("ynab", root, text(0), text(1));
  function print(printWidth) {
    const options = { tabWidth: 2, printWidth };
    const { doc } = decodeDoc(buffer, options);
    return printer.printDocToString(doc, options);
  }
  const wide = print(5);
  assert.equal(wide.formatted, "nna b");
  assert.equal(wide.cursorNodeText, "nn");

  const narrow = print(4);
  assert.equal(narrow.formatted, "yna\nb");
  assert.equal(narrow.cursorNodeText, "yn");
  assert.throws(() => decodeDoc(document("yn", choice(0), text(0), text(1))));
});

test("a shorter prefix retains the break that selected it", () => {
  const group = [3, 0, ...word(1), ...text(2), 2, 0, ...text(3), 17, 3];
  const body = [9, ...word(3)];
  const choice = [
    36,
    ...word(2),
    ...word(2),
    ...word(1),
    ...word(1),
    ...word(2),
  ];
  const options = { tabWidth: 2, printWidth: 4 };
  // The alternatives can share a fragment or just the group ID.
  for (const selected of [body, group]) {
    const buffer = document(
      "xyab",
      choice,
      [...text(0), ...selected],
      [...text(0), ...text(1), ...body],
      group,
    );
    const { doc } = decodeDoc(buffer, options);
    assert.equal(printer.printDocToString(doc, options).formatted, "xa\nb");
  }
});

test("both indentation branches must be valid even when one is unused", () => {
  assert.throws(() => decodeDoc(choice(3, 2)));
  assert.throws(() => decodeDoc(choice(0, 65)));

  const cycle = document("x", [31, 0, 64, ...word(1), ...word(0)], text(0));
  assert.throws(() => decodeDoc(cycle));
  const missing = document("x", [31, 0, 64, ...word(1), ...word(2)], text(0));
  assert.throws(() => decodeDoc(missing));
});

function render(buffer, tabWidth, useTabs = false) {
  const options = { tabWidth, useTabs, printWidth: 80 };
  const { doc } = decodeDoc(buffer, options);
  return printer.printDocToString(doc, options).formatted;
}

test("template prefixes count tab stops from the marked root", () => {
  const prefix = [32, ...word(0), ...word(3)];
  const body = [2, 2, ...text(3)];
  const scope = [4, ...prefix, ...body, 17, 4, 17, 4];
  const buffer = document("\t \tx", scope);
  assert.equal(render(buffer, 0), "\n   x");
  assert.equal(render(buffer, 2), "\n    x");
  assert.equal(render(buffer, 4), "\n        x");
  assert.equal(render(buffer, 4, true), "\n\t\tx");
  assert.throws(() => decodeDoc(document("\t!\tx", scope)));
  assert.throws(() => decodeDoc(document("", scope)));
  assert.throws(() => decodeDoc(document("   ", [...prefix, 17, 33])));
});

test("a partial indent aligns continuations and pads inline text independently", () => {
  const remaining = document("x", [33, ...word(2), 2, 2, ...text(0), 17, 4]);
  assert.equal(render(remaining, 1), "\nx");
  assert.equal(render(remaining, 4), "\n  x");
  assert.equal(render(remaining, 4, true), "\nx");

  const padding = document("x", [34, ...word(1), ...text(0)]);
  assert.equal(render(padding, 0), " x");
  assert.equal(render(padding, 4), "   x");
  assert.equal(render(padding, 4, true), "\tx");
});

test("fixed alignment becomes one indent under tabs", () => {
  const buffer = document("x", [35, ...word(2), 2, 2, ...text(0), 17, 4]);
  assert.equal(render(buffer, 4), "\n  x");
  assert.equal(render(buffer, 4, true), "\n\tx");

  const zero = document("x", [35, ...word(0), 2, 2, ...text(0), 17, 35]);
  assert.equal(render(zero, 4), "\nx");
  assert.equal(render(zero, 4, true), "\n\tx");
});
