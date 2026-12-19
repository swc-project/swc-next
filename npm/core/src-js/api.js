import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput, throwIfErrors } from "@swc-next/protocol/output";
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

  return { parseSync, generateSync, transformSync, mergePlugins };
}
