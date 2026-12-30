import path from "node:path";
import { defineConfig, mergeRslibConfig } from "@rslib/core";

const root = import.meta.dirname;
const components = {
  core: ["index"],
  parser: ["index"],
  generator: ["index"],
  transformer: ["index"],
  minifier: ["index"],
  formatter: ["index", "document"],
  "formatter-prettier-plugin": [
    "css/index",
    "css/native",
    "graphql/index",
    "graphql/native",
    "javascript/index",
    "javascript/native",
    "json/index",
    "json/native",
    "markdown/index",
    "markdown/native",
    "markup/index",
    "markup/native",
    "toml/index",
    "toml/native",
    "yaml/index",
    "yaml/native",
  ],
};

const wasmApiComponents = {
  core: ["api"],
  parser: ["api"],
  generator: ["api"],
  transformer: ["api"],
  minifier: ["api"],
  formatter: ["api", "document"],
};

const pifeHint = "@swc-next-pife-(start|end)";
const pifeComment = new RegExp(`/\\* ${pifeHint} \\*/`, "g");

function createLibConfig({
  id,
  component,
  entries,
  target,
  distDir,
  copy,
  externals,
  eagerDecoderAsset,
}) {
  const directory = path.join(root, "npm", component);
  const source = path.join(directory, "src-js");
  return {
    id,
    format: "esm",
    bundle: true,
    syntax: "es2022",
    source: {
      entry: Object.fromEntries(
        entries.map((entry) => [entry, path.join(source, `${entry}.js`)]),
      ),
    },
    ...(eagerDecoderAsset && {
      tools: { rspack: restoreDecoderHints(eagerDecoderAsset) },
    }),
    output: {
      target,
      distPath: { root: distDir },
      // Native/Wasm build tools also write artifacts to dist.
      cleanDistPath: false,
      ...(copy && { copy }),
      autoExternal: false,
      externals,
      minify: {
        jsOptions: {
          minimizerOptions: {
            compress: {
              module: true,
              toplevel: false,
              inline: 0,
              reduce_vars: false,
            },
            mangle: { toplevel: false },
            ...(eagerDecoderAsset && {
              format: { comments: { regex: pifeHint } },
            }),
          },
        },
      },
    },
  };
}

const baseConfig = defineConfig({
  lib: [
    ...Object.entries(components).map(([component, entries]) =>
      createLibConfig({
        id: component,
        component,
        entries,
        target: "node",
        distDir: path.join(root, "npm", component, "dist"),
        copy: [
          {
            from: "{**/*.d.ts,binding.js}",
            context: path.join(root, "npm", component, "src-js"),
          },
        ],
        externals: ["./binding.js", "@swc-next/walker", "@swc-next/walker/internal"],
        eagerDecoderAsset:
          component === "core" || component === "parser" ? "index.js" : null,
      }),
    ),
    ...Object.entries(wasmApiComponents).map(([component, entries]) =>
      createLibConfig({
        id: `${component}-wasm`,
        component,
        entries,
        target: "web",
        distDir: path.join(root, "npm", component, "dist", "wasm"),
        externals: ["@swc-next/walker", "@swc-next/walker/internal"],
        eagerDecoderAsset:
          component === "core" || component === "parser" ? "api.js" : null,
      }),
    ),
  ],
});

export default mergeRslibConfig(baseConfig, {
  lib: [
    {
      id: "formatter-prettier-plugin",
      output: {
        externals: [
          "prettier",
          "prettier/doc",
          "prettier/plugins/estree",
          "prettier/plugins/html",
        ],
      },
    },
  ],
});

// =================================== AI Slop ================================================

function restoreDecoderHints(assetName) {
  return (_, { appendPlugins, rspack }) => {
    const name = "DecoderCompilationHints";
    appendPlugins({
      apply(compiler) {
        compiler.hooks.thisCompilation.tap(name, (compilation) => {
          // Restore parentheses after SWC minifies the bundle and before source maps are emitted.
          compilation.hooks.processAssets.tap(
            {
              name,
              stage: rspack.Compilation.PROCESS_ASSETS_STAGE_OPTIMIZE_SIZE + 1,
            },
            () => {
              const { source } = compilation.getAsset(assetName);
              const code = source.source().toString();
              const hints = [...code.matchAll(pifeComment)];
              if (hints.length !== 12) {
                throw new Error(
                  "Expected six pairs of decoder compilation hints",
                );
              }
              const updated = new rspack.sources.ReplaceSource(source);
              let depth = 0;
              for (const hint of hints) {
                const [comment, edge] = hint;
                const start = hint.index;
                const end = start + comment.length;
                const opening = edge === "start";
                const nextToFunction = opening
                  ? /^\s*function\b/.test(code.slice(end))
                  : /}\s*$/.test(code.slice(0, start));
                depth += opening ? 1 : -1;
                if (depth < 0 || !nextToFunction) {
                  throw new Error("Misplaced decoder compilation hint");
                }
                updated.replace(start, end - 1, opening ? "(" : ")");
              }
              if (depth !== 0) {
                throw new Error("Unbalanced decoder compilation hints");
              }
              compilation.updateAsset(assetName, updated);
            },
          );
        });
      },
    });
  };
}
