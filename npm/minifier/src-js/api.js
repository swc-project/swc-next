import { encodeSource } from "@swc-next/protocol/source";
import { encodeMinifyApiOptions } from "@swc-next/protocol/minify";
import { decodeJsOutput, throwIfErrors } from "@swc-next/protocol/output";

export function createApi(binding) {
  const { minifySync: __minifySync } = binding;

  function minifySync(source, options) {
    const config = encodeMinifyApiOptions(options);
    const output = __minifySync(encodeSource(source), source.length, config);
    const result = decodeJsOutput(output, source, options?.filename);
    throwIfErrors(result.diagnostics, source, options?.filename);
    return result;
  }

  return { minifySync };
}
