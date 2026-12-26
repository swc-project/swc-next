declare const roundtripMetadataBrand: unique symbol;

/** Opaque side table preserving internal AST metadata across decode/encode round-trips. */
export interface AstRoundtripMetadata {
  readonly [roundtripMetadataBrand]: true;
}

export interface RoundtripMetadataOptions {
  /** Preserve parameter list spans and exact binding ranges across round-trips. */
  parameterSpans?: boolean;
  /** Preserve `CallExpression.pure` and `NewExpression.pure` flags across round-trips. */
  pureCalls?: boolean;
}

/** Create an opaque round-trip metadata collector for `decode` and `encode`.
 * Internal API/format, not covered by semver.
 */
export declare function createRoundtripMetadata(
  options?: RoundtripMetadataOptions,
): AstRoundtripMetadata;
