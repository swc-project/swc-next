// Browser smoke tests for the assembled @swc-next/*-wasm packages.

import { expect, test } from "@rstest/core";

import initCore, * as core from "../../dist/wasm-package/browser.js";
import initParser, * as parser from "../../../parser/dist/wasm-package/browser.js";
import initGenerator, { generateSync } from "../../../generator/dist/wasm-package/browser.js";
import initTransformer, { transformSync } from "../../../transformer/dist/wasm-package/browser.js";
import initMinifier, { minifySync } from "../../../minifier/dist/wasm-package/browser.js";
import initFormatter, { printDocBufferSync } from "../../../formatter/dist/wasm-package/browser.js";
import { encodeDoc } from "../../../formatter/dist/wasm-package/document.js";

test("core-wasm exposes parsing, walking, generation, and transformation", async () => {
  await initCore();
  expect("Lang" in core).toBe(false);
  expect("SourceType" in core).toBe(false);
  expect("CommentMode" in core).toBe(false);
  expect(core.langFromPath("input.ts")).toBe("ts");
  expect(core.sourceTypeFromPath("input.cjs")).toBe("commonjs");

  const result = core.parseSync("/* 😀 */ const value = 1;", {
    lang: "ts",
    sourceType: "script",
    comments: "none",
  });
  core.parseSync("const other = 0;");
  const { program } = result;
  expect(program.body[0].declarations[0].id.name).toBe("value");
  program.body[0].declarations[0].init.value = 2;
  expect(core.generateSync(program).code).toBe("const value = 2;\n");

  expect(typeof core.walk).toBe("function");
  const transformed = core.transformSync("const answer: number = 42; debugger;", {
    filename: "input.ts",
    plugins: [{
      name: "remove-debugger",
      visitor: {
        DebuggerStatement(_node, ctx) {
          ctx.remove();
        },
      },
    }],
  });
  expect(transformed).toEqual({ code: "const answer = 42;\n", diagnostics: [] });
});

test("focused *-wasm packages work in the browser", async () => {
  await Promise.all([
    initParser(),
    initGenerator(),
    initTransformer(),
    initMinifier(),
    initFormatter(),
  ]);

  expect(parser.langFromPath("a.tsx")).toBe("tsx");
  const { program } = parser.parseSync("const value = 1;");
  expect(generateSync(program).code).toBe("const value = 1;\n");
  expect(
    transformSync("const value: number = 1;", { filename: "index.ts" }).code,
  ).toBe("const value = 1;\n");
  expect(
    minifySync("export const value = 1 + 2;", { generator: { minify: true } }).code,
  ).toBe("export const value=3;");

  const { buffer } = encodeDoc(["const ", "a = 1;"]);
  expect(printDocBufferSync(buffer)).toBe("const a = 1;");
});
