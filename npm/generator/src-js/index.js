import * as binding from "./binding.js";
import { createApi } from "./api.js";

export const { generateSync } = createApi(binding);
