import * as binding from "./binding.js";
import { createApi } from "./api.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export * from "./walker/index.ts";
export const { parseSync, generateSync, transformSync } = createApi(binding);
