import { encodeParserConfig } from "@swc-next/protocol/parser";
import {
  encodeFormatterConfig,
  decodeFormatDocOutput,
} from "@swc-next/protocol/formatter";

export function formatJsDoc(
  formatBuffer,
  source,
  parser,
  options,
  includeEmbeds = false,
) {
  if (typeof includeEmbeds !== "boolean")
    throw new TypeError("includeEmbeds must be a boolean");
  return formatDocument(formatBuffer, source, parser, options, includeEmbeds);
}

export function formatDocument(formatBuffer, source, parser, options, ...args) {
  if (typeof source !== "string")
    throw new TypeError("source must be a string");
  const result = decodeFormatDocOutput(
    formatBuffer(
      source,
      encodeParserConfig(parser),
      encodeFormatterConfig(options),
      ...args,
    ),
    source,
  );
  if (result.error) {
    const error = new SyntaxError(result.error.message);
    error.start = result.error.start;
    error.end = result.error.end;
    throw error;
  }
  return result.buffer;
}
