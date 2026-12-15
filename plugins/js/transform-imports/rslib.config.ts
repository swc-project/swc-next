import { defineConfig } from "@rslib/core";

export default defineConfig({
  source: {
    entry: {
      index: "./src/index.ts",
    },
  },
  lib: [{ format: "esm", bundle: true, dts: true, syntax: "es2022" }],
  output: { minify: false },
});
