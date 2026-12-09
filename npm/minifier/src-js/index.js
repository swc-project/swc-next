import { minifySync as __minifySync } from "./binding.js";
import { encodeSource } from "@swc-next/protocol/source";
import { encodeMinifyApiOptions } from "@swc-next/protocol/minify";
import { decodeJsOutput } from "@swc-next/protocol/output";

export function minifySync(source, options) {
  const config = encodeMinifyApiOptions(options);
  const output = __minifySync(encodeSource(source), source.length, config);
  return decodeJsOutput(output, source, options?.filename);
}
