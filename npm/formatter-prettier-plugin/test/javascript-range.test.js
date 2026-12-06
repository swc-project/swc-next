import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { printers } from "prettier/plugins/estree";
import * as postcss from "prettier/plugins/postcss";
import * as plugin from "@swc-next/formatter-prettier-plugin/javascript";

const host = process.env.SWC_PRETTIER_RANGE_HOST;
const prettier = await import(host ?? "prettier");
const skip =
  !host &&
  !printers.estree.getRangeNodes &&
  "requires Prettier's getRangeNodes hook";
const js = { parser: "swc", plugins: [plugin] };

describe("Prettier plugin range formatting", { skip }, () => {
  test("formats the selected statement and keeps a required boundary semicolon", async () => {
    const source = "const first=1;\nconst second=2;";
    assert.equal(
      await prettier.format(source, { ...js, rangeEnd: 14 }),
      "const first = 1;\nconst second=2;",
    );

    const boundary = "const xs=get();\n[0].forEach(log);";
    assert.equal(
      await prettier.format(boundary, {
        ...js,
        semi: false,
        rangeEnd: boundary.indexOf("\n"),
      }),
      "const xs = get();\n[0].forEach(log);",
    );

    const leadingGuard = "const a=1\n;[1].map(f)\nconst b=2";
    assert.equal(
      await prettier.format(leadingGuard, {
        ...js,
        semi: false,
        rangeEnd: leadingGuard.indexOf("\n"),
      }),
      "const a = 1\n;[1].map(f)\nconst b=2",
    );

    const second = "foo()\nx=>x";
    assert.equal(
      await prettier.format(second, { ...js, rangeStart: second.indexOf("x") }),
      "foo()\n;(x) => x;",
    );
  });

  test("formats only the embedded template in the selected statement", async () => {
    const source =
      "const a=css`p{a:b}`;\nfunction f(){\n  return css`color:${a+b};`;\n}\n";
    const start = source.indexOf("color");
    const actual = await prettier.format(source, {
      ...js,
      plugins: [plugin, postcss],
      rangeStart: start,
      rangeEnd: start + 1,
    });
    assert.equal(
      actual,
      source.replace("`color:${a+b};`", "`\n    color: ${a + b};\n  `"),
    );
  });

  test("range offsets follow the original JavaScript string and file type", async () => {
    const source =
      '\uFEFFconst first="😀";\r\nconst value:number=1;\r\nconst last=2;';
    const start = source.indexOf("number");
    const options = {
      plugins: [plugin],
      filepath: "input.ts",
      endOfLine: "auto",
    };
    assert.equal(
      await prettier.format(source, {
        ...options,
        rangeStart: start,
        rangeEnd: start + 1,
      }),
      source.replace("value:number=1", "value: number = 1"),
    );
    assert.equal(
      await prettier.format(source, {
        ...options,
        rangeStart: start,
        rangeEnd: start,
      }),
      source,
    );

    const tsx = "const node=<b>😀</b>;\nconst last=2;";
    const surrogate = tsx.indexOf("😀") + 1;
    assert.equal(
      await prettier.format(tsx, {
        ...js,
        parser: "swc-tsx",
        rangeStart: surrogate,
        rangeEnd: surrogate + 1,
      }),
      tsx.replace("node=", "node = "),
    );
  });

  test("accepted multiline arguments refine only the selected call chain", async () => {
    const prefix = '\uFEFFconst first="😀";\n';
    const chain = "const chain=a.d(css`\ncolor:red\n`).e(css`\nmargin:0\n`);";
    const suffix = "\nconst last=2;";
    assert.equal(
      await prettier.format(prefix + chain + suffix, {
        ...js,
        plugins: [plugin, postcss],
        rangeStart: prefix.length,
        rangeEnd: prefix.length + chain.length,
      }),
      prefix +
        "const chain = a\n  .d(css`\n    color: red;\n  `)\n  .e(css`\n    margin: 0;\n  `);" +
        suffix,
    );
  });

  test("concurrent requests on the same source keep their own ranges", async () => {
    const source = "const first=1;\nconst second=2;\n\n";
    const [first, second, whole] = await Promise.all([
      prettier.format(source, { ...js, rangeEnd: 5 }),
      prettier.format(source, {
        ...js,
        rangeStart: source.indexOf("second"),
        semi: false,
      }),
      prettier.format(source, js),
    ]);
    assert.equal(first, "const first = 1;\nconst second=2;\n\n");
    assert.equal(second, "const first=1;\nconst second = 2\n\n");
    assert.equal(whole, "const first = 1;\nconst second = 2;\n");
  });

  test("ranges reaching the end retain the original trailing whitespace and cursor", async () => {
    const source = "const a=1;\r\nconst b=2; \t\r\n\r\n";
    const options = {
      ...js,
      endOfLine: "auto",
      rangeStart: source.indexOf("b="),
    };
    const expected = source.replace("b=2", "b = 2");
    const result = await prettier.formatWithCursor(source, {
      ...options,
      cursorOffset: source.length - 2,
    });
    assert.equal(result.formatted, expected);
    assert.equal(result.cursorOffset, expected.length - 2);
    assert.equal(
      await prettier.format(source, {
        ...options,
        rangeStart: source.indexOf("\t"),
      }),
      source,
    );
  });

  test("a whitespace selection in a static block only formats its body", async () => {
    const source =
      "class C{\n  static {\n    let x=1;\n    use( x );\n  }\n  foo( ){return 2}\n}";
    const start = source.indexOf("    use");
    assert.equal(
      await prettier.format(source, {
        ...js,
        rangeStart: start,
        rangeEnd: start + 2,
      }),
      "class C{\n  static {\n    let x = 1;\n    use(x);\n  }\n  foo( ){return 2}\n}",
    );
  });

  test("range layout starts at the original column and preserves comment boundaries", async () => {
    const source =
      "before(); call(first,second); // keep  \nconst after=1;  \nend( );";
    const expected =
      "before(); call(\n  first,\n  second,\n); // keep\nconst after=1;  \nend( );";
    const start = source.indexOf("first");
    assert.equal(
      await prettier.format(source, {
        ...js,
        rangeStart: start,
        rangeEnd: start + 1,
        printWidth: 21,
      }),
      expected,
    );
  });

  test("range printing retains line context and relocates the editor cursor", async () => {
    const source = "function f( ){\n    call(first,second);\n}";
    const start = source.indexOf("first");
    const options = {
      ...js,
      printWidth: 21,
      rangeStart: start,
      rangeEnd: start + 1,
    };
    const expected =
      "function f( ){\n    call(\n      first,\n      second,\n    );\n}";
    const inside = await prettier.formatWithCursor(source, {
      ...options,
      cursorOffset: source.indexOf("second") + 2,
    });
    assert.equal(inside.formatted, expected);
    assert.equal(inside.cursorOffset, expected.indexOf("second") + 2);

    const after = await prettier.formatWithCursor(source, {
      ...options,
      cursorOffset: source.indexOf("}"),
    });
    assert.equal(after.cursorOffset, expected.indexOf("}"));
    const before = await prettier.formatWithCursor(source, {
      ...options,
      cursorOffset: 3,
    });
    assert.equal(before.cursorOffset, 3);
  });

  test("tab stops determine the available width without rewriting the source prefix", async () => {
    const source = "function f( ){\n \tcall(first,second);\n}";
    const start = source.indexOf("first");
    const options = {
      ...js,
      rangeStart: start,
      rangeEnd: start + 1,
      tabWidth: 4,
      useTabs: true,
    };
    const narrow = await prettier.formatWithCursor(source, {
      ...options,
      printWidth: 23,
      cursorOffset: source.indexOf("second") + 2,
    });
    assert.equal(
      narrow.formatted,
      "function f( ){\n \tcall(\n\t\tfirst,\n\t\tsecond,\n\t);\n}",
    );
    assert.equal(narrow.cursorOffset, narrow.formatted.indexOf("second") + 2);
    assert.equal(
      await prettier.format(source, { ...options, printWidth: 24 }),
      source.replace("first,second", "first, second"),
    );
  });

  test("range formatting respects ignored input and reports full-source errors", async () => {
    const source = "// prettier-ignore\nconst x={  value:1 };\nconst y=2;";
    const start = source.indexOf("value");
    assert.equal(
      await prettier.format(source, {
        ...js,
        rangeStart: start,
        rangeEnd: start + 1,
      }),
      source,
    );
    await assert.rejects(
      prettier.format('const first="😀";\nconst = 2;', { ...js, rangeEnd: 6 }),
      (error) => {
        assert.ok(error instanceof SyntaxError);
        assert.deepEqual(error.loc.start, { line: 2, column: 7 });
        assert.equal(
          error.message,
          "Unexpected token '=' in binding pattern (2:7)",
        );
        return true;
      },
    );
  });
});
