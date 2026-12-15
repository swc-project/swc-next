// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/tests/fixture.rs>
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import test from "node:test";

import { transformSync } from "@swc-next/core";
import transformImports, { type Config } from "../dist/index.js";

const fixtureRoot = join(import.meta.dirname, "fixture");

// SWC: <https://github.com/swc-project/plugins/blob/0e6b7cd9b73f3320758ce33847c73e223b96967f/packages/transform-imports/transform/tests/fixture.rs#L17>
const config: Config = {
  "react-bootstrap": {
    transform: "react-bootstrap/lib/{{member}}",
    preventFullImport: false,
    skipDefaultConversion: false,
    handleDefaultImport: true,
    handleNamespaceImport: true,
  },
  "my-library/?(((\\w*)?/?)*)": {
    transform: "my-library/{{ matches.[1] }}/{{member}}",
    preventFullImport: false,
    skipDefaultConversion: false,
    handleDefaultImport: true,
    handleNamespaceImport: true,
  },
  "my-library-2": {
    transform: "my-library-2/{{ camelCase member }}",
    preventFullImport: false,
    skipDefaultConversion: true,
    handleDefaultImport: true,
    handleNamespaceImport: true,
  },
  "my-library-3": {
    transform: "my-library-3/{{ kebabCase member }}",
    preventFullImport: false,
    skipDefaultConversion: true,
    handleDefaultImport: true,
    handleNamespaceImport: true,
  },
  "my-library-4": {
    transform: [
      ["foo", "my-library-4/this_is_foo"],
      ["bar", "my-library-4/bar"],
      [
        "use(\\w*)",
        "my-library-4/{{ kebabCase member }}/{{ kebabCase memberMatches.[1] }}",
      ],
      ["(\\w*)Icon", "my-library-4/{{ kebabCase memberMatches.[1] }}"],
      ["*", "my-library-4/{{ upperCase member }}"],
    ],
    preventFullImport: false,
    skipDefaultConversion: true,
    handleDefaultImport: true,
    handleNamespaceImport: true,
  },
  "my-(module-namespace|default|mixed-(named|star))": {
    transform: "transformed-{{matches.[1]}}",
    preventFullImport: false,
    skipDefaultConversion: true,
    handleDefaultImport: true,
    handleNamespaceImport: true,
  },
  "^(\\..*)(\\.tsx?)$": {
    transform: "{{matches.[1]}}.js",
    preventFullImport: false,
    skipDefaultConversion: false,
    handleDefaultImport: false,
    handleNamespaceImport: false,
  },
  antd: {
    transform: "antd/lib/{{ kebabCase member }}",
    preventFullImport: false,
    skipDefaultConversion: false,
    handleDefaultImport: true,
    handleNamespaceImport: true,
    style: "style",
  },
};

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
    filename: "input.jsx",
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

    const { code, diagnostics } = transformSync(input, {
      filename: "input.jsx",
      transformer: { jsx: false },
      plugins: [transformImports(config)],
    });

    assert.deepEqual(diagnostics, []);
    assert.equal(code, normalize(expected));
  });
}
