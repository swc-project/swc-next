import { expect, test } from "@rstest/core";
import { parseSync, generateSync, walk } from "@swc-next/core-ffi3";

const ast = (source) => parseSync(source).program;

test("edits round-trip through the FFI3 encoder and parser", () => {
  const replacement = ast("replacement(nested());").body[0].expression;
  const before = ast("before();").body[0];
  const after = ast("after();").body[0];
  const seen = [];
  const { program } = parseSync("#!/usr/bin/env node\ndebugger; original(); tail();");
  walk(program, {
    Hashbang(node) {
      seen.push("hashbang");
      node.value = "/usr/bin/env bun";
    },
    DebuggerStatement(_, ctx) { ctx.remove(); },
    ExpressionStatement(node, ctx) {
      if (node.expression.callee.name === "original") {
        ctx.insertBefore(before);
        ctx.insertAfter(after);
      }
    },
    CallExpression(node, ctx) {
      seen.push(node.callee.name);
      if (node.callee.name === "original") ctx.replace(replacement);
    },
  });
  const { code } = generateSync(program);
  expect(seen).toEqual(["hashbang", "original", "nested", "after", "tail"]);
  expect(code).toBe("#!/usr/bin/env bun\nbefore();\nreplacement(nested());\nafter();\ntail();\n");
  expect(parseSync(code).diagnostics).toEqual([]);
});
