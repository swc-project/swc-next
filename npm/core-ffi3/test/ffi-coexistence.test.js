import assert from "node:assert/strict";
import test from "node:test";
import * as legacy from "@swc-next/core";
import * as ffi3 from "@swc-next/core-ffi3";

const LAZY_NODE = Symbol.for("@swc-next/lazy-node");

test("legacy and FFI3 APIs coexist", () => {
  const source = 'const name = "é😀";';
  const plain = legacy.parseSync(source);
  const lazy = ffi3.parseSync(source);

  assert.equal(plain.program[LAZY_NODE], undefined);
  assert.notEqual(lazy.program[LAZY_NODE], undefined);
  assert.equal(legacy.generateSync(plain.program).code, `${source}\n`);
  assert.equal(ffi3.generateSync(lazy.program).code, `${source}\n`);

  plain.program.body[0].declarations[0].id.name = "legacy";
  lazy.program.body[0].declarations[0].id.name = "lazy";
  assert.equal(legacy.generateSync(plain.program).code, 'const legacy = "é😀";\n');
  assert.equal(ffi3.generateSync(lazy.program).code, 'const lazy = "é😀";\n');
});
