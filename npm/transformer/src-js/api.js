import { createSemantic } from "@swc-next/semantic";
import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput } from "@swc-next/protocol/output";
import { createJsPluginRunner } from "@swc-next/protocol/js-plugins";

export function createApi(binding) {
  const { transformSync: __transformSync } = binding;

  function transformSync(source, options) {
    if (typeof source !== "string")
      throw new TypeError("source must be a string");
    const config = encodeTransformApiOptions(options, true);
    if (options?.plugins !== undefined) {
      const runner = createJsPluginRunner(options.plugins, createSemantic);
      if (runner !== null) {
        const filename = options.filename;
        const output = runner.run(
          __transformSync,
          source,
          encodeSource(source),
          config.slice(),
        );
        const result = decodeJsOutput(output, source, filename);
        runner.throwIfErrors(result.diagnostics, source, filename);
        return result;
      }
    }
    const output = __transformSync(encodeSource(source), source.length, config);
    return decodeJsOutput(output, source, options?.filename);
  }

  return { transformSync };
}
