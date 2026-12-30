declare const roundtripMetadataBrand: unique symbol;

/** Opaque side table preserving internal AST metadata across decode/encode round-trips. */
export interface AstRoundtripMetadata {
  readonly [roundtripMetadataBrand]: true;
}

export interface RoundtripMetadataOptions {
  /** Preserve `FormalParameters` spans across round-trips. */
  parameterSpans?: boolean;
  /** Preserve PURE on calls, constructors, and tagged templates with unchanged targets. */
  pureCalls?: boolean;
}

/** Create an opaque round-trip metadata collector for `decode` and `encode`.
 * Internal API/format, not covered by semver.
 */
export declare function createRoundtripMetadata(
  options?: RoundtripMetadataOptions,
): AstRoundtripMetadata;
