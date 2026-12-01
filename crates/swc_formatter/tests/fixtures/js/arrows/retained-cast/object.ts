export const createConfig = (env) => /** @type {import("./types").Config} */ ({ mode: env.mode, entry: "./src/index.js", output: { path: "dist" } });
