import { defineConfig } from "@rslib/core";

export default defineConfig({
  source: {
    entry: {
      index: "./src/index.ts",
      internal: "./src/internal.ts",
      core: "./src/core.ts",
      "child-visitors": "./src/child-visitors.ts",
      "visitor-keys": "./src/visitor-keys.ts",
    },
  },
  lib: [{ format: "esm", bundle: false, dts: true, syntax: "es2022" }],
  output: { minify: false },
});
