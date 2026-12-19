import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput, throwIfErrors } from "@swc-next/protocol/output";
import { createJsPluginRunner, mergePlugins } from "@swc-next/protocol/js-plugins";

export function createApi(binding) {
  const { transformSync: __transformSync } = binding;

  function transformSync(source, options) {
    if (typeof source !== "string")
      throw new TypeError("source must be a string");
    const config = encodeTransformApiOptions(options, true);
    let output;
    if (options?.plugins !== undefined) {
      const runner = createJsPluginRunner(options.plugins);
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
    const result = decodeJsOutput(output, source, options?.filename);
    throwIfErrors(result.diagnostics, source, options?.filename);
    return result;
  }

  return { transformSync, mergePlugins };
}
