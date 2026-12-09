import { encodeSource } from "@swc-next/protocol/source";
import { encodeMinifyApiOptions } from "@swc-next/protocol/minify";
import { encodeTransformApiOptions } from "@swc-next/protocol/transform";
import { decodeJsOutput } from "@swc-next/protocol/output";
import {
  parseSync as __parseSync,
  generateSync as __generateSync,
  transformSync as __transformSync,
  minifySync as __minifySync,
} from "./swc-next-core.browser.mjs";
import { decode } from "@swc-next/protocol/ast/decode";
import { encodeParserConfig } from "@swc-next/protocol/parser";
import { encode } from "@swc-next/protocol/ast/encode";
import { encodeGeneratorConfig } from "@swc-next/protocol/generator";

export {
  default,
  langFromPath,
  sourceTypeFromPath,
} from "./swc-next-core.browser.mjs";

export function parseSync(source, options) {
  const parserConfig = encodeParserConfig(options);
  const buffer = __parseSync(encodeSource(source), source.length, parserConfig);
  const result = decode(buffer, source);
  if (!options?.errorRecovery) {
    const diagnostics = result.diagnostics;
    if (diagnostics.length) throw diagnostics[0];
  }
  return result;
}

export function generateSync(program, options) {
  const code = __generateSync(...encode(program), encodeGeneratorConfig(options));
  return { code };
}

export function transformSync(source, options) {
  const config = encodeTransformApiOptions(options);
  const output = __transformSync(encodeSource(source), source.length, config);
  return decodeJsOutput(output, source, options?.filename);
}

export function minifySync(source, options) {
  const config = encodeMinifyApiOptions(options);
  const output = __minifySync(encodeSource(source), source.length, config);
  return decodeJsOutput(output, source, options?.filename);
}
