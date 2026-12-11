import * as binding from "./binding.js";
import { createApi } from "./api.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export * from "@swc-next/walker";
export const { parseSync, generateSync, transformSync } = createApi(binding);
