import { expect, test } from "@rstest/core";

import init, { runTest } from "../../../target/wasm-package/wasm-plugin-backend-js/wasm-plugin-backend-js.browser.mjs";
import { cases } from "./cases.mjs";

for (const name of cases) {
  test(name, async () => {
    await init();
    await expect(runTest(name)).resolves.toBeUndefined();
  });
}
