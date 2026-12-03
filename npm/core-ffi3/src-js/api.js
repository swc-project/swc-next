import { encodeSource } from "@swc-next/protocol/source";
import { encodeParserConfig } from "@swc-next/protocol/parser";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput } from "@swc-next/protocol/output";
import { encodeGeneratorConfig } from "@swc-next/protocol/generator";
import { decode } from "./protocol/decode.js";
import { encode, encodeDelta } from "./protocol/encode.js";
import { encodeSourceOwned } from "./protocol/source.js";

export function createApi(binding) {
  function parseSync(source, options) {
    const parserConfig = encodeParserConfig(options);
    const sourceBytes = encodeSourceOwned(source);
    const buffer = binding.parseSync(sourceBytes, source.length, parserConfig);
    const result = decode(buffer, source, sourceBytes);
    if (!options?.errorRecovery) {
      const diagnostics = result.diagnostics;
      if (diagnostics.length) throw diagnostics[0];
    }
    return result;
  }

  function generateSync(program, options) {
    const generatorConfig = encodeGeneratorConfig(options);
    const delta = encodeDelta(program);
    if (delta !== null) {
      const code = binding.generateSyncDelta(delta[0], delta[1], delta[2], generatorConfig);
      return { code };
    }
    const code = binding.generateSync(...encode(program), generatorConfig);
    return { code };
  }

  function transformSync(source, options) {
    const config = encodeTransformApiOptions(options);
    const output = binding.transformSync(encodeSource(source), source.length, config);
    return decodeJsOutput(output);
  }

  return { parseSync, generateSync, transformSync };
}
