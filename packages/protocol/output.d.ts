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

export interface DiagnosticError extends SyntaxError {
  readonly diagnostics: Diagnostic[];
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
  diagnostics?: Diagnostic[];
}

/** Throw a `DiagnosticError` (`SyntaxError` with `diagnostics` attached) if any error diagnostic is present. */
export declare function throwIfErrors(
  diagnostics: Diagnostic[],
  source?: string,
  filename?: string,
): void;

/** Decode a native fast-path result or a packed native/Wasm buffer.
 * Set `includeDiagnostics` to false to omit non-error diagnostics from the result.
 * Throws a `DiagnosticError` (`SyntaxError` with `diagnostics` attached) if any error diagnostic is present.
 * Internal API/format, not covered by semver. Use a matching SWC Next binding.
 */
export declare function decodeJsOutput(
  output: string | [string, string, string[]] | Uint8Array,
  source?: string,
  filename?: string,
  includeDiagnostics?: boolean,
): JsOutput;
