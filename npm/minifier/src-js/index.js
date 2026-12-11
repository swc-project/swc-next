import * as binding from "./binding.js";
import { createApi } from "./api.js";

export const { minifySync } = createApi(binding);
