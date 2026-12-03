import * as binding from "./swc-next-core-ffi3.browser.mjs";
import { createApi } from "./api.js";

export { default, langFromPath, sourceTypeFromPath } from "./swc-next-core-ffi3.browser.mjs";
export * from "./walker/index.ts";
export const { parseSync, generateSync, transformSync } = createApi(binding);
