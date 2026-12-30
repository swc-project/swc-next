declare const roundtripMetadataBrand: unique symbol;

/** Opaque side table preserving internal AST metadata across decode/encode round-trips. */
export interface AstRoundtripMetadata {
  readonly [roundtripMetadataBrand]: true;
}

export interface RoundtripMetadataOptions {
  /** Preserve `FormalParameters` spans across round-trips. */
  parameterSpans?: boolean;
  /** Preserve exact TypeScript binding pattern ends across round-trips. */
  bindingEnds?: boolean;
  /** Preserve `CallExpression.pure` and `NewExpression.pure` flags across round-trips. */
  pureCalls?: boolean;
}

/** Create an opaque round-trip metadata collector for `decode` and `encode`.
 * Internal API/format, not covered by semver.
 */
export declare function createRoundtripMetadata(
  options?: RoundtripMetadataOptions,
): AstRoundtripMetadata;
