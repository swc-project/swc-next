import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const forceWasi = process.env.NAPI_RS_FORCE_WASI;
const binding = forceWasi === "true" || forceWasi === "error"
  ? require("./swc-next-core-ffi3.node.mjs")
  : require("./swc-next-core-ffi3.node");

export const {
  generateSync,
  generateSyncDelta,
  langFromPath,
  parseSync,
  sourceTypeFromPath,
  transformSync,
} = binding;
