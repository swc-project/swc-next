import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput } from "@swc-next/protocol/output";
import { createJsPluginRunner, createWasmPluginLoader, mergePlugins } from "@swc-next/protocol/js-plugins";

export function createApi(binding) {
  const { loadWasmPlugins, LoadedWasmPlugin, readWasmPlugin } = createWasmPluginLoader(binding);
  const { transformSync: __transformSync } = binding;

  function transformSync(source, options) {
    if (typeof source !== "string")
      throw new TypeError("source must be a string");
    const config = encodeTransformApiOptions(options, true);
    let output;
    if (options?.plugins !== undefined) {
      const runner = createJsPluginRunner(options.plugins, readWasmPlugin);
      if (runner !== null) {
        output = runner.run(
          __transformSync,
          source,
          encodeSource(source),
          config.slice(),
        );
      }
    }
    if (output === undefined) {
      output = __transformSync(encodeSource(source), source.length, config);
    }
    return decodeJsOutput(output, source, options?.filename);
  }

  return { transformSync, mergePlugins, loadWasmPlugins, LoadedWasmPlugin };
}
