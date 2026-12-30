// Round trip: Rust AST -> Rust encoder / JS decoder -> ESTree
//                      -> JS encoder / Rust decoder -> Rust AST
//
// The current ESTree spec cannot represent all the information in the Rust AST.
// As a workaround, the JS decoder saves the missing information in side tables
// so the JS encoder can restore it on the way back to Rust.
export function createRoundtripMetadata(options) {
  return {
    parameterSpans: options?.parameterSpans ? new WeakMap() : undefined,
    bindingEnds: options?.bindingEnds ? { index: undefined, data: undefined } : undefined,
    pureCalls: options?.pureCalls ? new WeakSet() : undefined,
  };
}
