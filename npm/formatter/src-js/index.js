import * as binding from "./binding.js";
import { createApi } from "./api.js";

export const { printDocBufferSync, printDocBufferWithCursorSync, printRange } =
  createApi(binding, { isWasm: binding.wasmBinding });
