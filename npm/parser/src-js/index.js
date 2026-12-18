import * as binding from "./binding.js";
import { createApi } from "./api.js";

export { langFromPath, sourceTypeFromPath } from "./binding.js";
export const { parseSync } = createApi(binding);
