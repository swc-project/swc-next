import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { cases } from "./cases.mjs";

const [outputDir = "target/wasm-package/wasm-plugin-backend-js"] = process.argv.slice(2);
const bindingPath = resolve(
  process.env.WASM_PLUGIN_JS_BACKEND_BINDING ??
    resolve(outputDir, "wasm-plugin-backend-js.node.mjs"),
);
const { runTest } = await import(pathToFileURL(bindingPath).href);

for (const name of cases) {
  runTest(name);
  console.log(`ok ${name}`);
}
