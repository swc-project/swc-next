// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/react-remove-properties/transform/tests/fixture.rs>
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import test from "node:test";

import { transformSync } from "@swc-next/core";
import reactRemoveProperties from "../dist/index.js";

const fixtureRoot = join(import.meta.dirname, "fixture");

function collectInputs(dir: string): string[] {
  const results: string[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...collectInputs(full));
    } else if (entry.name === "input.js") {
      results.push(full);
    }
  }
  return results.sort();
}

function normalize(source: string): string {
  const { code, diagnostics } = transformSync(source, {
    parser: { lang: "jsx", preserveParens: false },
    transformer: { jsx: false },
  });
  assert.deepEqual(diagnostics, []);
  return code;
}

for (const inputPath of collectInputs(fixtureRoot)) {
  const name = relative(fixtureRoot, dirname(inputPath));
  test(name, () => {
    const input = readFileSync(inputPath, "utf8");
    const expected = readFileSync(join(dirname(inputPath), "output.js"), "utf8");
    const options = name.includes("custom")
      ? { properties: ["^data-custom$"] }
      : undefined;

    const { code, diagnostics } = transformSync(input, {
      parser: { lang: "jsx", preserveParens: false },
      transformer: { jsx: false },
      plugins: [reactRemoveProperties(options)],
    });

    assert.deepEqual(diagnostics, []);
    assert.equal(code, normalize(expected));
  });
}
