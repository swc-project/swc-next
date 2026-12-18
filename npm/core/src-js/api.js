import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput } from "@swc-next/protocol/output";
import { createJsPluginRunner, mergePlugins } from "@swc-next/protocol/js-plugins";
import { decode, hasDiagnostics } from "@swc-next/protocol/ast/decode";
import {
  decodeWithSemantic,
  encodeParseApiOptions,
} from "@swc-next/protocol/parser";
import { encode } from "@swc-next/protocol/ast/encode";
import { encodeGeneratorConfig } from "@swc-next/protocol/generator";

export function createApi(binding) {
  const {
    parseSync: __parseSync,
    generateSync: __generateSync,
    transformSync: __transformSync,
  } = binding;

  function parseSync(source, options) {
    const parserConfig = encodeParseApiOptions(options);
    const buffer = __parseSync(encodeSource(source), source.length, parserConfig);
    if (options?.semantic === true) {
      return decodeWithSemantic(buffer, source, options.errorRecovery);
    } else {
      if (!options?.errorRecovery && hasDiagnostics(buffer)) {
        throw decode(buffer, source).diagnostics[0];
      }
      return decode(buffer, source);
    }
  }

  function generateSync(program, options) {
    const generatorConfig = encodeGeneratorConfig(options);
    const code = __generateSync(...encode(program), generatorConfig);
    return { code };
  }

  function transformSync(source, options) {
    if (typeof source !== "string")
      throw new TypeError("source must be a string");
    const config = encodeTransformApiOptions(options, true);
    if (options?.plugins !== undefined) {
      const runner = createJsPluginRunner(options.plugins);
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

  return { parseSync, generateSync, transformSync, mergePlugins };
}
