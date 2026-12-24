import { encodeSource } from "@swc-next/protocol/source";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput, throwIfErrors } from "@swc-next/protocol/output";
import { createJsPluginRunner, createWasmPluginLoader, mergePlugins } from "@swc-next/protocol/js-plugins";
import { decode, hasDiagnostics } from "@swc-next/protocol/ast/decode";
import {
  decodeWithSemantic,
  encodeParseApiOptions,
} from "@swc-next/protocol/parser";
import { encode } from "@swc-next/protocol/ast/encode";
import { encodeGeneratorConfig } from "@swc-next/protocol/generator";

export function createApi(binding) {
  const { loadWasmPlugins, LoadedWasmPlugin, readWasmPlugin } = createWasmPluginLoader(binding);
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
        throwIfErrors(decode(buffer, source).diagnostics, source);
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

  return { parseSync, generateSync, transformSync, mergePlugins, loadWasmPlugins, LoadedWasmPlugin };
}
