import { expect, test } from "@rstest/core";
import init, { loadWasmPlugins, transformSync } from "../../dist/wasm-package/browser.js";
import { descriptor, noop } from "../wasm-plugin-fixtures.js";

test("loads a large guest asynchronously on the browser main thread", async () => {
  await init();
  // A passive 8 MiB data segment survives relinking. Chromium forbids a
  // synchronous WebAssembly.Module of this size on the main thread.
  const section = [11, 0x86, 0x80, 0x80, 4, 1, 1, 0x80, 0x80, 0x80, 4];
  const source = new Uint8Array(noop.length + section.length + 8 * 1024 * 1024);
  source.set(noop);
  source.set(section, noop.length);
  const [plugin] = await loadWasmPlugins([descriptor("large", source)]);
  expect(transformSync("value;", { plugins: [plugin] }).code).toBe("value;\n");
});
