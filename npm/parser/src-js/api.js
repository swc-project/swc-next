import { encodeSource } from "@swc-next/protocol/source";
import { decode, hasDiagnostics } from "@swc-next/protocol/ast/decode";
import { throwIfErrors } from "@swc-next/protocol/output";
import {
  decodeWithSemantic,
  encodeParseApiOptions,
} from "@swc-next/protocol/parser";

export function createApi(binding) {
  const { parseSync: __parseSync } = binding;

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

  return { parseSync };
}
