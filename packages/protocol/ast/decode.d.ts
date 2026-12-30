import type { Program } from "@swc-next/types";
import type { ModuleRecord } from "@swc-next/types/module";
import type { AstRoundtripMetadata } from "./roundtrip.js";

export interface Comment {
  type: "Line" | "Block";
  value: string;
  start: number;
  end: number;
}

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

export interface DecodeResult {
  readonly program: Program;
  readonly comments: Comment[];
  readonly diagnostics: Diagnostic[];
  readonly module: ModuleRecord;
}

export interface DecodeOptions {
  /** Set when decoding a transformed AST whose spans may no longer match original source tokens. */
  transformed?: boolean;
  /** UTF-8 bytes of the original source, used when decoding non-ASCII transformed ASTs. */
  sourceBytes?: Uint8Array;
  /** Opaque round-trip metadata collector created by `createRoundtripMetadata`. */
  metadata?: AstRoundtripMetadata;
}

/** Check whether a parser buffer carries any serialized diagnostics without allocating a DecodeResult.
 * Internal API/format, not covered by semver.
 */
export declare function hasDiagnostics(buffer: Uint8Array): boolean;

/** Decode a buffer produced by a matching SWC Next parser crate into ESTree.
 * Internal use only: this API and format do not follow semver and may change in any release.
 */
export declare function decode(
  buffer: Uint8Array,
  source: string,
  options?: DecodeOptions,
): DecodeResult;

/** Decode a JavaScript buffer produced by a matching SWC Next parser crate.
 * Internal API/format, not covered by semver.
 */
export declare function decodeJs(
  buffer: Uint8Array,
  source: string,
  options?: DecodeOptions,
): DecodeResult;

/** Decode a TypeScript buffer produced by a matching SWC Next parser crate.
 * Internal API/format, not covered by semver.
 */
export declare function decodeTs(
  buffer: Uint8Array,
  source: string,
  options?: DecodeOptions,
): DecodeResult;
