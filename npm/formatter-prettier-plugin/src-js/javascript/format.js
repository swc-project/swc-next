import { encodeParserConfig } from "@swc-next/protocol/parser";
import { encodeFormatterConfig } from "@swc-next/protocol/formatter";
import { documentBuffer } from "../result.js";

export function formatJsDoc(
  formatBuffer,
  source,
  parser,
  options,
  includeEmbeds = false,
  codeFence = false,
) {
  if (typeof includeEmbeds !== "boolean")
    throw new TypeError("includeEmbeds must be a boolean");
  if (typeof codeFence !== "boolean")
    throw new TypeError("codeFence must be a boolean");
  return formatDocument(
    formatBuffer,
    source,
    parser,
    options,
    includeEmbeds,
    codeFence,
  );
}

export function formatDocument(formatBuffer, source, parser, options, ...args) {
  if (typeof source !== "string")
    throw new TypeError("source must be a string");
  return documentBuffer(
    formatBuffer(
      source,
      encodeParserConfig(parser),
      encodeFormatterConfig(options),
      ...args,
    ),
    source,
  );
}
