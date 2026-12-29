import * as binding from "./binding.js";
import { createApi } from "./api.js";

export const { transformSync, mergePlugins, loadWasmPlugins, LoadedWasmPlugin } = createApi(binding);
