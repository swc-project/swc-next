import assert from "node:assert/strict";
import test from "node:test";
import { printRange } from "@swc-next/formatter";
import { formatRange } from "@swc-next/formatter-prettier-plugin/javascript/native";

test("the native host consumes the plugin's actual UTF-16 range and SWCD", () => {
  const source = "const first=1;\nconst second=2;";
  const document = formatRange(source, { start: 6, end: 11 });
  assert.equal(document.start, 0);
  assert.equal(document.end, 14);
  assert.ok(document.docBuffer instanceof Uint8Array);
  assert.deepEqual(printRange(source, document), {
    start: 0,
    end: 14,
    replacement: "const first = 1;",
  });

  const boundary = "const xs=get();\n[0].forEach(log);";
  const selected = formatRange(
    boundary,
    { start: 6, end: 8 },
    { semicolons: "as-needed" },
  );
  assert.deepEqual(printRange(boundary, selected), {
    start: 0,
    end: 15,
    replacement: "const xs = get();",
  });
});

test("native replacement layout uses the original column and configured line endings", () => {
  const source =
    "\uFEFFconst emoji='😀';\r\nfunction f( ){\r\n    call(first,second); // keep\r\n}\r\n\r\n";
  const start = source.indexOf("first");
  const syntax = { lineEnding: "crlf" };
  const layout = { lineWidth: 21, ...syntax };
  const document = formatRange(source, { start, end: start + 1 }, syntax);
  const edit = printRange(source, document, layout);
  assert.equal(
    source.slice(edit.start, edit.end),
    "call(first,second); // keep",
  );
  assert.equal(
    edit.replacement,
    "call(\r\n      first,\r\n      second,\r\n    ); // keep",
  );
  const whole = "\uFEFFlet a=1;";
  const full = formatRange(whole, { start: 0, end: whole.length }, syntax);
  assert.deepEqual(printRange(whole, full, layout), {
    start: 0,
    end: whole.length,
    replacement: "\uFEFFlet a = 1;\r\n",
  });
});

test("native selection forwards dialect options, source offsets and errors", () => {
  const source = 'const s:string="😀";\nconst b=2;';
  const half = source.indexOf("😀") + 1;
  const document = formatRange(
    source,
    { start: half, end: half + 1 },
    { lang: "ts", quoteStyle: "single" },
  );
  assert.deepEqual(printRange(source, document), {
    start: 0,
    end: source.indexOf("\n"),
    replacement: "const s: string = '😀';",
  });

  const invalid = 'const s="😀";\nconst = 2;';
  assert.throws(
    () => formatRange(invalid, { start: 0, end: 1 }),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.equal(invalid.slice(error.start, error.end), "=");
      return true;
    },
  );
  assert.throws(() => formatRange(source, { start: -1, end: 2 }), RangeError);
  assert.throws(() => formatRange(source, { start: 2, end: 1 }), RangeError);
  assert.throws(() => formatRange(source, { start: 0, end: 1.5 }), RangeError);
  assert.throws(
    () => formatRange(source, { start: 0, end: source.length + 1 }),
    RangeError,
  );
});

test("empty, ignored and unchanged selections yield no native edit", () => {
  const source = "// prettier-ignore\nconst x={  value:1 };\nconst y = 2;";
  const start = source.indexOf("value");
  assert.equal(formatRange(source, { start, end: start }), null);
  const ignored = formatRange(source, { start, end: start + 1 });
  assert.equal(ignored, null);
  assert.equal(printRange(source, ignored), null);
  const unchanged = formatRange(source, {
    start: source.indexOf("y ="),
    end: source.length,
  });
  assert.ok(unchanged);
  assert.equal(printRange(source, unchanged), null);
});
