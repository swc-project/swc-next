import { expect, test } from "@rstest/core";

import init, { runTest } from "../../../target/wasm-package/wasm-plugin-backend-js/wasm-plugin-backend-js.browser.mjs";
import { instantiateWasmPlugin } from "../../../packages/protocol/js-plugins/instantiate.js";
import { cases } from "./cases.mjs";

for (const name of cases) {
  test(name, async () => {
    await init();
    await expect(runTest(name, instantiateWasmPlugin)).resolves.toBeUndefined();
  });
}
