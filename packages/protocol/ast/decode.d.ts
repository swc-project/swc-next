import type { Program } from "@swc-next/types";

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
}

declare const roundtripMetadataBrand: unique symbol;

/** Opaque side table preserving internal AST metadata across decode/encode round-trips. */
export interface AstRoundtripMetadata {
  readonly [roundtripMetadataBrand]: true;
}

export interface RoundtripMetadataOptions {
  /** Preserve `FormalParameters` spans across round-trips. */
  parameterSpans?: boolean;
  /** Preserve `CallExpression.pure` flags across round-trips. */
  pureCalls?: boolean;
}

export interface DecodeOptions {
  /** UTF-8 bytes of the original source, used when decoding transformed ASTs. */
  sourceBytes?: Uint8Array;
  /** Opaque round-trip metadata collector created by `createRoundtripMetadata`. */
  metadata?: AstRoundtripMetadata;
}

/** Create an opaque round-trip metadata collector for `decode` and `encode`.
 * Internal API/format, not covered by semver.
 */
export declare function createRoundtripMetadata(
  options?: RoundtripMetadataOptions,
): AstRoundtripMetadata;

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
