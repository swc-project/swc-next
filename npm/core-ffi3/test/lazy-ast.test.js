import assert from "node:assert/strict";
import test from "node:test";
import { parseSync, generateSync, walk } from "@swc-next/core-ffi3";

const LAZY_NODE = Symbol.for("@swc-next/lazy-node");

test("lazy AST walks numerically and encodes only dirty subtrees", () => {
  const untouched = parseSync("function f(a, b) { return a + b; } const x = f(1, 2);").program;
  const untouchedAst = untouched[LAZY_NODE]._ast;
  assert.equal(untouchedAst.hydratedCount, 1);

  let hits = 0;
  walk(untouched, {
    MemberExpression() { hits++; },
  });
  assert.equal(hits, 0);
  assert.equal(untouchedAst.hydratedCount, 1);
  assert.equal(untouchedAst.dirtyNodes.length, 0);
  assert.equal(generateSync(untouched).code, "function f(a, b) {\n  return a + b;\n}\nconst x = f(1, 2);\n");

  const rewritten = parseSync("const a = import.meta.env.MODE; const b = import.meta.url;").program;
  const rewrittenAst = rewritten[LAZY_NODE]._ast;
  walk(rewritten, {
    MemberExpression(node) {
      if (!node.computed && !node.optional && node.property.type === "Identifier" && node.property.name === "env"
        && node.object.type === "MetaProperty" && node.object.meta.name === "import" && node.object.property.name === "meta") {
        const replacement = { type: "Identifier", name: "temp", start: node.object.start, end: node.object.end };
        node.object = replacement;
        // Post-attachment mutation on a plain JS object is picked up at encode time.
        replacement.name = "process";
      }
    },
  });
  assert.equal(rewrittenAst.dirtyNodes.length, 1);
  assert.equal(rewrittenAst.materializedLists.length, 0);
  assert.equal(generateSync(rewritten).code, "const a = process.env.MODE;\nconst b = import.meta.url;\n");
  // Repeated encode calls remain idempotent.
  assert.equal(generateSync(rewritten).code, "const a = process.env.MODE;\nconst b = import.meta.url;\n");

  // Direct array index assignment on materialized lists is detected by syncDirtyLists.
  const listEdited = parseSync("const a = 1; const b = 2;").program;
  assert.equal(Array.isArray(listEdited.body), true);
  assert.equal(listEdited.body[0], listEdited.body[0]);
  listEdited.body[0] = { type: "DebuggerStatement" };
  assert.equal(generateSync(listEdited).code, "debugger;\nconst b = 2;\n");
});
