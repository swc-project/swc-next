import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import * as prettier from "prettier";
import { builders, printer } from "prettier/doc";
import * as graphql from "prettier/plugins/graphql";
import * as html from "prettier/plugins/html";
import * as markdownGuest from "prettier/plugins/markdown";
import * as postcss from "prettier/plugins/postcss";
import { printDocBufferSync } from "@swc-next/formatter";
import * as cssPlugin from "@swc-next/formatter-prettier-plugin/css";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";
import { formatRange } from "@swc-next/formatter-prettier-plugin/javascript/native";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import { formatJsDocBufferSync } from "../dist/binding.js";
import { decodeDoc } from "../src-js/decode.js";
import { decodeTemplates } from "../src-js/javascript/templates.js";
import { formatJsDoc } from "../src-js/javascript/format.js";

const guestPlugins = [postcss, graphql, html, markdownGuest];

const format = (source, options) =>
  prettier.format(source, {
    parser: "swc",
    plugins: [javascript, ...guestPlugins],
    ...options,
  });

async function check(source, expected, options) {
  const actual = await format(source, options);
  assert.equal(actual, expected);
  assert.equal(await format(actual, options), actual);
}

async function checkAgainstPrettier(source, expected, options) {
  const parser = options?.parser === "swc-ts" ? "typescript" : "babel";
  const reference = await prettier.format(source, {
    ...options,
    parser,
    plugins: guestPlugins,
  });
  assert.equal(reference, expected);
  await check(source, reference, options);
}

test("requirePragma checks the first docblock after an optional shebang", async () => {
  const options = { requirePragma: true };
  await checkAgainstPrettier(
    "#!/usr/bin/env node\n/** @format */\nconst x=1",
    "#!/usr/bin/env node\n/** @format */\nconst x = 1;\n",
    options,
  );
  await checkAgainstPrettier(
    "/* @prettier */\nconst x:number=1",
    "/* @prettier */\nconst x: number = 1;\n",
    { ...options, parser: "swc-ts", insertPragma: true },
  );

  const late = "/* License */\n/** @format */\nconst x=1";
  await checkAgainstPrettier(late, late, options);

  const unmarked = "const x=1";
  await checkAgainstPrettier(unmarked, unmarked, {
    ...options,
    insertPragma: true,
  });
});

test("requirePragma preserves unmarked input and cursor before parsing", async () => {
  const source = "\uFEFF// @format\r\nconst = 1";
  const cursorOffset = source.indexOf("=");
  const result = await prettier.formatWithCursor(source, {
    plugins: [javascript],
    parser: "swc-tsx",
    requirePragma: true,
    cursorOffset,
  });
  assert.equal(result.formatted, source);
  assert.equal(result.cursorOffset, cursorOffset);
});

test("insertPragma adds @format once and preserves existing tags", async () => {
  const options = { insertPragma: true };
  await checkAgainstPrettier(
    "#!/usr/bin/env node\nconst x=1",
    "#!/usr/bin/env node\n/** @format */\n\nconst x = 1;\n",
    options,
  );
  await checkAgainstPrettier(
    "/** @license MIT */\nconst x:number=1",
    "/**\n * @format\n * @license MIT\n */\n\nconst x: number = 1;\n",
    { ...options, parser: "swc-ts" },
  );
  await checkAgainstPrettier(
    "/** @prettier */\nconst x=1",
    "/** @prettier */\nconst x = 1;\n",
    options,
  );
});

test("checkIgnorePragma skips marked files even when requirePragma matches", async () => {
  const options = { checkIgnorePragma: true };
  const ignored = "/* @noformat */\nconst x=1";
  await checkAgainstPrettier(ignored, ignored, options);
  await checkAgainstPrettier(ignored, ignored, {
    ...options,
    insertPragma: true,
  });
  await checkAgainstPrettier(ignored, "/* @noformat */\nconst x = 1;\n");

  const both = "/**\n * @format\n * @noprettier -- generated\n */\nconst x=1";
  await checkAgainstPrettier(both, both, { ...options, requirePragma: true });

  await checkAgainstPrettier("const x=1", "const x = 1;\n", options);
});

test("Rust exports complete interpolation Docs with byte-accurate raw quasis", () => {
  const source =
    "// 😀\r\nstyled.button`/* λ */\r\ncolor: ${\r\n choose(theme.primary,other.color)\r\n};`";
  const buffer = formatJsDoc(formatJsDocBufferSync, source, {}, {}, true);
  const { labelData, fragments } = decodeDoc(buffer);
  const { embeds, layouts } = decodeTemplates(labelData, fragments, source);
  assert.equal(embeds.length, 1);
  assert.equal(
    source.slice(embeds[0].start, embeds[0].end),
    source.slice(source.indexOf("`")),
  );
  assert.deepEqual(
    embeds[0].quasis.map((q) => q.raw),
    ["/* λ */\ncolor: ", ";"],
  );
  const [hole] = layouts[0].holes;
  const printHole = (printWidth) =>
    printer.printDocToString(hole, { printWidth, tabWidth: 2 }).formatted;
  assert.equal(printHole(80), "${choose(theme.primary, other.color)}");
  assert.equal(
    printHole(20),
    "${choose(\n  theme.primary,\n  other.color,\n)}",
  );
});

test("uses the SWC stylesheet guest for CSS template fragments", async (t) => {
  const parse = t.mock.method(cssPlugin.parsers["swc-scss"], "parse");
  const options = { parser: "swc", plugins: [javascript, cssPlugin] };
  const source = "styled.button`width:${n}px;color:${theme.fg}`";
  const output = await prettier.format(source, options);
  assert.equal(
    output,
    "styled.button`\n  width: ${n}px;\n  color: ${theme.fg};\n`;\n",
  );
  assert.equal(parse.mock.callCount(), 1);
  assert.equal(await prettier.format(output, options), output);

  const disabled = { ...options, embeddedLanguageFormatting: "off" };
  assert.equal(await prettier.format(source, disabled), source + ";\n");
  assert.equal(parse.mock.callCount(), 2);

  const property = "css`--x: ${a // note\n};`";
  assert.equal(
    await prettier.format(property, options),
    "css`\n  --x: ${\n    a // note\n  };\n`;\n",
  );

  const rule = "css`${shared}\n@media (width:${n}px){color:red}`";
  const media = await prettier.format(rule, options);
  assert.equal(
    media,
    "css`\n  ${shared}\n  @media (width: ${n}px) {\n    color: red;\n  }\n`;\n",
  );
  assert.equal(await prettier.format(media, options), media);

  const list = "css`font: ${weight} ${size} ${family}\n`";
  assert.equal(
    await prettier.format(list, options),
    "css`\n  font: ${weight} ${size} ${family};\n`;\n",
  );

  const statements = "css`${base};${extra};color:red`";
  await check(
    statements,
    "css`\n  ${base};\n  ${extra};\n  color: red;\n`;\n",
    options,
  );

  await checkAgainstPrettier(
    "css`${prop}:\n${value}`",
    "css`\n  ${prop}: ${value}\n`;\n",
    options,
  );

  await checkAgainstPrettier(
    "css`.${name}:hover,.${name}:focus{color:red}`",
    "css`\n  .${name}:hover,.${name}:focus {\n    color: red;\n  }\n`;\n",
    options,
  );

  const invalid = "css`a{color:${x+y}`";
  assert.equal(
    await prettier.format(invalid, options),
    "css`a{color:${x + y}`;\n",
  );
});

test("styled components compose CSS declarations and Rust arrow expressions", async () => {
  await checkAgainstPrettier(
    "const Button=styled.button`color:${({theme})=>theme.primary};padding:8px;`",
    "const Button = styled.button`\n  color: ${({ theme }) => theme.primary};\n  padding: 8px;\n`;\n",
  );
  await check(
    "css`--x: ${a // note\n};`",
    "css`\n  --x: ${\n    a // note\n  };\n`;\n",
  );
  await checkAgainstPrettier(
    "const B=styled(Component).attrs({})`color:${(p: Props)=>p.color};`",
    "const B = styled(Component).attrs({})`\n  color: ${(p: Props) => p.color};\n`;\n",
    { parser: "swc-ts" },
  );
});

test("the final CSS group fits the real interpolation at width 46 and breaks at 45", async () => {
  const source = "css`background: linear-gradient(${color}, blue);`";
  await checkAgainstPrettier(
    source,
    "css`\n  background: linear-gradient(${color}, blue);\n`;\n",
    { printWidth: 46 },
  );
  await checkAgainstPrettier(
    source,
    "css`\n  background: linear-gradient(\n    ${color},\n    blue\n  );\n`;\n",
    { printWidth: 45 },
  );
  const longer = "css`background: linear-gradient(${theme.color}, blue);`";
  await checkAgainstPrettier(
    longer,
    "css`\n  background: linear-gradient(\n    ${theme.color},\n    blue\n  );\n`;\n",
    { printWidth: 46 },
  );
});

test("calls and arrows select their CSS layout only when a guest succeeds", async () => {
  await check(
    "use(css`a{color:red}`)",
    "use(css`\n  a {\n    color: red;\n  }\n`);\n",
  );
  await check(
    "const f=()=>css`color:red`",
    "const f = () => css`\n  color: red;\n`;\n",
  );
  const invalidCall = "use(css`this_is_intentionally_a_long_name:{`)";
  await check(
    invalidCall,
    await format(invalidCall, {
      printWidth: 30,
      embeddedLanguageFormatting: "off",
    }),
    { printWidth: 30 },
  );
  const invalidArrow = "const f=()=>css`this_is_intentionally_a_long_name:{`";
  await check(
    invalidArrow,
    await format(invalidArrow, {
      printWidth: 30,
      embeddedLanguageFormatting: "off",
    }),
    { printWidth: 30 },
  );
});

test("nested templates resolve inside interpolations and Markdown fences", async () => {
  await check(
    "css`color:${choose(css`a{b:c}`)};`",
    "css`\n  color: ${choose(css`\n    a {\n      b: c;\n    }\n  `)};\n`;\n",
  );
  await check(
    "```js\ncss`color:${color};`\n```",
    "```js\ncss`\n  color: ${color};\n`;\n```\n",
    { parser: "swc-markdown", plugins: [markdown, javascript] },
  );
});

test("single-line interpolations take their layout from the resolved nested template", async () => {
  await checkAgainstPrettier(
    "const Button = styled.button`${p => p.active && css`color:red;`}`;",
    "const Button = styled.button`\n  ${(p) =>\n    p.active &&\n    css`\n      color: red;\n    `}\n`;\n",
  );
  await checkAgainstPrettier(
    "const B = styled.button`${p => p.on ? css`color:red;` : css`color:blue;`}`;",
    "const B = styled.button`\n  ${(p) =>\n    p.on\n      ? css`\n          color: red;\n        `\n      : css`\n          color: blue;\n        `}\n`;\n",
  );
  await checkAgainstPrettier(
    "const B=`${aVeryLongName && html`<span>x</span>`}`;",
    "const B = `${aVeryLongName && html`<span>x</span>`}`;\n",
    { printWidth: 30 },
  );
  await checkAgainstPrettier(
    "const B=`${aVeryLongName && css`{`}`;",
    "const B = `${aVeryLongName && css`{`}`;\n",
    { printWidth: 30 },
  );
});

test("calls select their layout from the formatted template argument", async () => {
  await checkAgainstPrettier(
    "const v = html`\n<b>Hi</b>\n`.toString().trim();",
    "const v = html` <b>Hi</b> `.toString().trim();\n",
  );
  await checkAgainstPrettier(
    "a.d(md`\n`).e(html`\n<b>Hi</b>\n`);",
    "a.d(md``).e(html` <b>Hi</b> `);\n",
  );
  await checkAgainstPrettier(
    "a.d(md`\n`).e(md`Title`);",
    "a.d(md``).e(md`\nTitle\n`);\n",
  );
  await check("html` `;", "html` `;\n");

  await checkAgainstPrettier(
    "const x = a.d(css`color: red;`).e(css`margin: 0;`);",
    "const x = a\n  .d(css`\n    color: red;\n  `)\n  .e(css`\n    margin: 0;\n  `);\n",
  );
  await checkAgainstPrettier(
    "foo((css`color:red`));",
    "foo(css`\n  color: red;\n`);\n",
  );
  await checkAgainstPrettier(
    "foo?.(css`color:red`);",
    "foo?.(css`\n  color: red;\n`);\n",
  );
  const declined = "const x = a.d(css`\n  {\n`).e(css`\n  {\n`);";
  await check(
    declined,
    await format(declined, { embeddedLanguageFormatting: "off" }),
  );

  const mixed = "const x = a.d(css`color:red`).e(css`\n  {\n`);";
  const reference = await prettier.format(mixed, {
    parser: "babel",
    plugins: guestPlugins,
  });
  await check(mixed, reference);
});

test("CSS guest selection keeps JavaScript in charge of interpolations", async () => {
  await check("css`color:${a+b};`", "css`color:${a + b};`;\n", {
    embeddedLanguageFormatting: "off",
  });
  await check("custom`color:${a+b};`", "custom`color:${a + b};`;\n");
  await check(
    'css`--x:"@prettier-placeholder-0-id"; width:${a+b}px;`',
    'css`--x:"@prettier-placeholder-0-id"; width:${a + b}px;`;\n',
  );
  await check(
    "css`x:\\unicode; y:${a+b};`",
    "css`x:\\unicode; y:${a + b};`;\n",
  );
  await check(
    "// prettier-ignore\ncss`color:${a+b};`",
    "// prettier-ignore\ncss`color:${a+b};`;\n",
  );
  await check(
    "// @ts-expect-error\ncss`color:${missing};`",
    "// @ts-expect-error\ncss`\n  color: ${missing};\n`;\n",
    { parser: "swc-ts" },
  );
  const invalid =
    "css`\n        width:${\n choose(theme.primary,other.color)\n};\n broken:{`";
  await check(
    invalid,
    await format(invalid, {
      printWidth: 24,
      embeddedLanguageFormatting: "off",
    }),
    { printWidth: 24 },
  );
});

test("GraphQL guests keep fragment interpolations and fall back inside GraphQL comments", async () => {
  await checkAgainstPrettier(
    "gql`query Q{viewer{id}} ${fragments.main} ${other}`",
    "gql`\n  query Q {\n    viewer {\n      id\n    }\n  }\n  ${fragments.main}\n  ${other}\n`;\n",
  );
  await checkAgainstPrettier(
    "graphql(schema, `query{one two}`)",
    "graphql(\n  schema,\n  `\n    query {\n      one\n      two\n    }\n  `,\n);\n",
  );
  await checkAgainstPrettier(
    "gql`# ${name}\nquery { field }`",
    "gql`# ${name}\nquery { field }`;\n",
  );
});

test("HTML guests use cooked text, whitespace sensitivity and complete Rust interpolations", async () => {
  await checkAgainstPrettier(
    'html` <button title="${title}">${a+b}</button> `',
    'html`\n  <button title="${title}">${a + b}</button>\n`;\n',
    { htmlWhitespaceSensitivity: "ignore" },
  );
  await checkAgainstPrettier(
    'html`<span title="a\\x26b">\\${literal}</span>`',
    'html`<span title="a&b">\\${literal}</span>`;\n',
  );
  await checkAgainstPrettier(
    "const t=/* HTML */ `<div><b>你好</b><i>${user.name}</i></div>` as const",
    "const t = /* HTML */ `<div>\n  <b>你好</b\n  ><i>${user.name}</i>\n</div>` as const;\n",
    { parser: "swc-ts", printWidth: 28 },
  );
  await checkAgainstPrettier(
    "html`<script>const n=1</script>`",
    "html`<script>\n  const n = 1;\n</script>`;\n",
  );
  await checkAgainstPrettier(
    "html`<script>const tpl=html\\`<i>\\${inside} ${outside}</i>\\`;</script>`",
    "html`\n  <script>\n    const tpl = html\\`\n      <i>\\${inside} ${outside}</i>\n    \\`;\n  </script>\n`;\n",
    { htmlWhitespaceSensitivity: "ignore" },
  );
});

test("Angular templates format bindings and delegate component styles to SCSS", async () => {
  await checkAgainstPrettier(
    "@Component({template:`<p>{{user.name|uppercase}}</p>`,styles:[`p{color:red}`]}) class C {}",
    "@Component({\n  template: `<p>{{ user.name | uppercase }}</p>`,\n  styles: [\n    `\n      p {\n        color: red;\n      }\n    `,\n  ],\n})\nclass C {}\n",
    { parser: "swc-ts" },
  );
});

test("JSX CSS props and style children use the registered SCSS printer", async () => {
  await checkAgainstPrettier(
    "const out=<div css={`color:${a+b};`} />",
    "const out = (\n  <div\n    css={`\n      color: ${a + b};\n    `}\n  />\n);\n",
  );
  await checkAgainstPrettier(
    "const out=<style jsx>{`div{color:${color}}`}</style>",
    "const out = (\n  <style jsx>{`\n    div {\n      color: ${color};\n    }\n  `}</style>\n);\n",
  );
});

test("Markdown guests preserve template quoting and delegate nested code fences", async () => {
  await checkAgainstPrettier(
    "markdown`\n    \\`code\\`\n\n    * one\n`",
    "markdown`\n  \\`code\\`\n\n  - one\n`;\n",
  );
  await checkAgainstPrettier(
    "md`\n    \\`\\`\\`js\n    const n=1\n    \\`\\`\\`\n`",
    "md`\n  ~~~js\n  const n = 1;\n  ~~~\n`;\n",
  );
  await checkAgainstPrettier("md`*  item ${a+b}`", "md`*  item ${a + b}`;\n");
});

const formatNative = (source) =>
  printDocBufferSync(
    formatRange(source, { start: 0, end: source.length }).docBuffer,
  );

test("Markdown template margins and front matter agree across hosts", async () => {
  async function checkTemplate(source) {
    const expected = source + "\n";
    assert.equal(formatNative(source), expected);
    assert.equal(formatNative(expected), expected);
    await check(source, expected);
    await check(source, expected, { useTabs: true });
    await check(source, expected, { tabWidth: 4 });
  }

  await checkTemplate("const doc = md`\n  # Title\n`;");
  await checkTemplate("const doc = markdown`\n  Hello world\n`;");
  await checkTemplate("const doc = markdown`\n   ~~~\n     x\n   ~~~\n`;");
  await check(
    "function f() { return md`\n # Title\n\n * one\n`; }",
    "function f() {\n  return md`\n # Title\n\n - one\n  `;\n}\n",
  );
  await checkTemplate(
    "const doc = md`---\ntitle: Example\n---\n\n# Heading\n`;",
  );
  await checkTemplate('const doc = md`+++\ntitle = "Home"\n+++\n\n# Welcome`;');
  await checkTemplate("const doc = md`\n\tread();\n    parse();\n`;");
  await check(
    "const doc = markdown`  Example:\n\n    npm install\n`;",
    "const doc = markdown`\nExample:\n\n    npm install\n`;\n",
  );
  await check("md`---\n\n# Heading`", "md`\n***\n\n# Heading\n`;\n");
  await check("md`----\n\nA   *note*.\n`;", "md`\n***\n\nA _note_.\n`;\n");

  // The guest can close a header in the middle of a thematic break.
  const source = "md`---\ntitle:   Guide\n----\n\nA   *note*.\n`;";
  await check(source, source + "\n");
});

test("both Markdown hosts preserve the values passed to the tag", async () => {
  const content = (s) => s.replace(/^\n|\n$/gu, "");
  const values = (source) =>
    runInNewContext(source, {
      md(strings, ...expressions) {
        assert.equal(expressions.length, 0);
        return [content(strings[0]), content(strings.raw[0])];
      },
    });
  for (const source of [
    "md`[profile](/users/\\${id})`",
    "md`[manual](C:\\\\users\\\\notes.md)`",
    "md`Unicode escape: \\u1234`",
    "md`\n    console.log(42)\n\nA paragraph.\n`",
    "md`---\ntitle: Guide\n---\n\n# Title\n`",
    "md`+++\ntitle = 'Guide'\n+++\n`",
    "md`\n\tread();\n    write();\n`",
    "md`\n    \tnpm install\n        npm test\n`",
    "md`  ---\n  title: A\n  ---\n  # Title\n`",
    "md`\uFEFF---\ntitle: A\n---\n`",
    "md`    npm install\n    npm test`",
    "md`\n    const x = 1;\n    const y = 2;\n`",
    "md`\n    #!/bin/sh\n    # Install deps\n    npm  ci\n`",
  ]) {
    const original = values(source);
    for (const render of [format, formatNative]) {
      const output = await render(source);
      assert.deepEqual(values(output), original);
      assert.equal(await render(output), output);
    }
  }
});

test("HTML encodes a carriage return in the JavaScript template", async () => {
  await check(
    "html`<textarea>a\\rb</textarea>`",
    "html`<textarea>a\\rb</textarea>`;\n",
  );
});

test("the guest's HTML whitespace controls its enclosing arrow and call frames", async () => {
  await checkAgainstPrettier(
    "const f=()=> /* HTML */ ` <!--a--> x <!--b--> `",
    "const f = () => /* HTML */ `\n  <!--a-->\n  x\n  <!--b-->\n`;\n",
  );
  await checkAgainstPrettier(
    "const f=()=> /* HTML */ `<!--a--> x <!--b-->`",
    "const f = () =>\n  /* HTML */ `<!--a-->\n    x\n    <!--b-->`;\n",
  );
  await checkAgainstPrettier(
    "foo(/* HTML */ ` <!--a--> x <!--b--> `)",
    "foo(/* HTML */ `\n  <!--a-->\n  x\n  <!--b-->\n`);\n",
  );
});

test("the bridge emits sites for the syntax that owns the template", async () => {
  const cases = [
    ["(graphql.experimental)`query{x}`", ["graphql"]],
    ["graphql((`query{x}`))", ["graphql"]],
    ["graphql(`query{x}`, `query{y}`).then(done)", ["graphql", "graphql"]],
    ["new graphql(`query{x}`)", []],
    ["graphql(tag(`query{x}`))", []],
    ["graphql(other(`ignored`), (`query{x}`), () => `ignored`)", ["graphql"]],
    ["outer(graphql(`query{x}`), `ignored`)", ["graphql"]],
    ["const t = /* HTML */ (`<p> x </p>` as const)", ["html"]],
    ["const t = /* HTML */ `<p> x </p>`.trim()", []],
    ["const t = /* HTML */ `<p> x </p>` as string", []],
    ["/* HTML */ `<p> x </p>` as const;", []],
    ["render(); /* HTML */\n`<p> x </p>`", []],
    ["render(/* HTML */\n`<p> x </p>`)", ["html"]],
    ["const t = /*HTML*/ `<p> x </p>`", []],
    ["const t = /* GraphQL */ `query{x}`", ["graphql"]],
    ["const t = /* HTML */ /* note */ /* GraphQL */ (`query{x}`)", ["graphql"]],
    [
      "@Component({template:`<p>{{x|y}}</p>`,styles:[`p{color:red}`]}) class C {}",
      ["angular", "css"],
    ],
    ["Component({template:`<p>{{x|y}}</p>`})", []],
    ['@Component({["template"]:`<p>{{x|y}}</p>`}) class C {}', []],
    ["const t = Relay.QL`query{x}`", []],
    ["md`hello ${user}`", []],
  ];
  for (const [source, expected] of cases) {
    const parsed = javascript.parsers["swc-ts"].parse(source);
    const root = await javascript.printers.SWCFMT.preprocess(parsed, {});
    assert.deepEqual(
      root.embeds.map((site) => site.language),
      expected,
      source,
    );
  }
});

test("HTML keeps marker-like user text alongside a live interpolation", async () => {
  const marker = "PRETTIER_HTML_PLACEHOLDER_0_4294967300_IN_JS";
  await check("html`" + marker + "`", "html`" + marker + "`;\n");
  await check(
    "html` <p>" + marker + " ${a+b}</p> `",
    "html`\n  <p>" + marker + " ${a + b}</p>\n`;\n",
    { htmlWhitespaceSensitivity: "ignore" },
  );
});

function scssGuest(print) {
  return {
    parsers: {
      scss: {
        astFormat: "test-css",
        parse: (text) => ({ text }),
        locStart: () => 0,
        locEnd: (node) => node.text.length,
      },
    },
    printers: { "test-css": { print: ({ node }) => print(node.text) } },
  };
}

test("embedded layout cannot create template interpolations", async () => {
  const source = "css`a { background: url($ {1}); }`;";
  await check(source, source + "\n");

  const mixed = "css`a { background: url($ {1}); color: ${color}; }`;";
  await check(mixed, mixed + "\n");

  const jsx = "md`~~~jsx\nconst el = <A>\\${1}</A>;\n~~~`;";
  await check(jsx, jsx + "\n");

  const guest = scssGuest(() =>
    builders.conditionalGroup(["ok", ["$", builders.softline, "{1}"]]),
  );
  await check(source, source + "\n", { plugins: [javascript, guest] });
});

test("a guest must preserve every interpolation once and in source order in every layout", async () => {
  const source = "css`x:${f()} ${g()};`";
  const raw = "css`x:${f()} ${g()};`;\n";
  const [first, second] = [0, 1].map(
    (i) => "@prettier-placeholder-" + i + "-id",
  );
  const options = (print) => ({ plugins: [javascript, scssGuest(print)] });
  await check(
    source,
    raw,
    options(() => first),
  );
  await check(
    source,
    raw,
    options(() => [first, first, second]),
  );
  await check(
    source,
    raw,
    options(() => [second, first]),
  );
  await check(
    source,
    raw,
    options((text) => builders.conditionalGroup([text, first])),
  );
  await check(
    source,
    "css`\n  x:${f()} ${g()};\n`;\n",
    options(() =>
      builders.label(
        1,
        builders.conditionalGroup([
          ["x:", first, " ", second, ";"],
          ["x:", first, " ", second, ";"],
        ]),
      ),
    ),
  );
});
