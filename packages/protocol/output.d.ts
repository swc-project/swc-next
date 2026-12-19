export interface DiagnosticLabel {
  message: string;
  /** UTF-16 offset in the source. */
  start: number;
  /** UTF-16 offset in the source. */
  end: number;
}

export interface Diagnostic extends DiagnosticLabel {
  severity: "error" | "warning" | "hint" | "info";
  help?: string;
  labels: DiagnosticLabel[];
}

export interface SourceMap {
  version: number;
  sources: string[];
  sourcesContent: string[];
  names: string[];
  mappings: string;
}

export interface JsOutput {
  code: string;
  map?: SourceMap;
  diagnostics: Diagnostic[];
}

/** Decode a native fast-path result or a packed native/Wasm buffer.
 * Internal API/format, not covered by semver. Use a matching SWC Next binding.
 */
export declare function decodeJsOutput(
  output: string | [string, string, string[]] | Uint8Array,
  source?: string,
  filename?: string,
): JsOutput;

/** Throw a SyntaxError for the first error diagnostic, attaching all diagnostics. */
export declare function throwIfErrors(
  diagnostics: Diagnostic[],
  source?: string,
  filename?: string,
): void;
