import assert from "node:assert/strict";
import test from "node:test";
import * as prettier from "prettier";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";
import * as yaml from "@swc-next/formatter-prettier-plugin/yaml";

function format(source, options) {
  return prettier.format(source, {
    parser: "swc-yaml",
    plugins: [yaml],
    ...options,
  });
}

test("forwards YAML layout and scalar options", async () => {
  assert.equal(
    await format('group:\n  options: { title: "Hello" }\n', {
      tabWidth: 4,
      singleQuote: true,
      bracketSpacing: false,
    }),
    "group:\n    options: {title: 'Hello'}\n",
  );

  assert.equal(
    await format("list: [alpha, beta, gamma]\n", {
      printWidth: 15,
      trailingComma: "none",
    }),
    "list:\n  [\n    alpha,\n    beta,\n    gamma\n  ]\n",
  );

  assert.equal(
    await format("title: hello\n  world\n", { proseWrap: "never" }),
    "title: hello world\n",
  );
});

test("reports YAML errors at UTF-16 source offsets", async () => {
  const source = "[文😀}\n";
  await assert.rejects(format(source), (error) => {
    assert.ok(error instanceof SyntaxError);
    assert.equal(source.slice(error.start, error.end), "}");
    assert.deepEqual(error.loc.start, { line: 1, column: 5 });
    return true;
  });
});

test("uses swc-yaml for Markdown front matter and fenced blocks", async (t) => {
  const parse = t.mock.method(yaml.parsers["swc-yaml"], "parse");
  const body = "message: |+\n  value\n\n";
  const fence = "```yaml\n" + body + "```\n";
  const options = {
    parser: "swc-markdown",
    plugins: [markdown, yaml],
    singleQuote: true,
  };
  const result = await prettier.format(
    '---\ntitle:    "Hi"\n---\n\n' + fence,
    options,
  );
  assert.deepEqual(
    parse.mock.calls.map(({ arguments: args }) => args[0]).sort(),
    [body, 'title:    "Hi"\n'],
  );
  assert.equal(result, "---\ntitle: 'Hi'\n---\n\n" + fence);

  const frontMatter = "---\n" + body + "---\n";
  assert.equal(await prettier.format(frontMatter, options), frontMatter);
});

test("preserves YAML block endings in Prettier Markdown hosts", async () => {
  const source = "```yaml\nmessage:   |+\n  value\n\n```\n";
  for (const parser of ["markdown", "mdx", "remark"]) {
    const result = await prettier.format(source, { parser, plugins: [yaml] });
    assert.equal(result, "```yaml\nmessage: |+\n  value\n\n```\n");
  }
});
