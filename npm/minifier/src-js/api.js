import { encodeSource } from "@swc-next/protocol/source";
import { encodeMinifyApiOptions } from "@swc-next/protocol/minify";
import { decodeJsOutput } from "@swc-next/protocol/output";

export function createApi(binding) {
  const { minifySync: __minifySync } = binding;

  function minifySync(source, options) {
    const config = encodeMinifyApiOptions(options);
    const output = __minifySync(encodeSource(source), source.length, config);
    return decodeJsOutput(output, source, options?.filename, false);
  }

  return { minifySync };
}
