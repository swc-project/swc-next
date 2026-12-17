import { defineConfig } from "@rslib/core";

export default defineConfig({
  source: {
    entry: {
      index: "./src/**",
    },
  },
  lib: [{ format: "esm", bundle: false, dts: true, syntax: "es2022" }],
  output: { minify: false },
});
