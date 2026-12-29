import * as binding from "./binding.js";
import { createApi } from "./api.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export * from "@swc-next/walker";
export const { parseSync, generateSync, transformSync, mergePlugins, loadWasmPlugins, LoadedWasmPlugin } = createApi(binding);
