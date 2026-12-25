import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { instantiateWasmPlugin } from "../../../packages/protocol/js-plugins/instantiate.js";
import { cases } from "./cases.mjs";

const [outputDir = "target/wasm-package/wasm-plugin-backend-js"] = process.argv.slice(2);
if (!process.env.WASM_PLUGIN_JS_BACKEND_BINDING) {
  const moduleEntry = pathToFileURL(resolve(outputDir, "wasm-plugin-backend-js.module.mjs"));
  execFileSync(process.execPath, [
    "--input-type=module",
    "--eval",
    'const { runTest } = await import(process.argv[1]); const { instantiateWasmPlugin } = await import(process.argv[2]); await runTest("transform_plugins", instantiateWasmPlugin);',
    moduleEntry.href,
    new URL("../../../packages/protocol/js-plugins/instantiate.js", import.meta.url).href,
  ], { stdio: "inherit" });
  console.log("ok module entry");
}

const bindingPath = resolve(
  process.env.WASM_PLUGIN_JS_BACKEND_BINDING ??
    resolve(outputDir, "wasm-plugin-backend-js.node.mjs"),
);
const { runTest } = await import(pathToFileURL(bindingPath).href);

for (const name of cases) {
  await runTest(name, instantiateWasmPlugin);
  console.log(`ok ${name}`);
}
