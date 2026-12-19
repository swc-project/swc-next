import { transformSync } from "@swc-next/core";
import { reportDiagnostics, SwcNextLoaderError } from "./diagnostics.js";
import { normalizeSource, resolveTransformOptions } from "./options.js";

export { SwcNextLoaderError };

export function createLoader(customize) {
  return function swcNextLoader(source, inputSourceMap) {
    this.cacheable?.();

    const callback = this.callback;
    let input = "";
    let options;
    try {
      input = normalizeSource(source);
      options = resolveTransformOptions(this);
      if (customize?.options) {
        options = customize.options(options, this) ?? options;
      }

      const output = transformSync(input, options);
      const diagnosticError = reportDiagnostics(
        this,
        output.diagnostics,
        input,
        options.filename,
      );
      if (diagnosticError) {
        callback(diagnosticError);
        return;
      }

      const map = output.map;
      const result = customize?.result
        ? customize.result({ code: output.code, map, inputSourceMap }, this)
        : { code: output.code, map };

      callback(null, result.code, result.map);
    } catch (error) {
      if (Array.isArray(error?.diagnostics)) {
        const diagnosticError = reportDiagnostics(
          this,
          error.diagnostics,
          input,
          options?.filename,
        );
        if (diagnosticError) {
          callback(diagnosticError);
          return;
        }
      }
      callback(error);
    }
  };
}

const swcNextLoader = createLoader();

export default swcNextLoader;
