// JS plugins use ESTree as an intermediate representation of the Rust AST.
// ESTree cannot express every Rust AST detail. A parameter array has no span,
// a typed binding hides the pattern's own end, and calls have no PURE flag.
// Share this metadata between decode and encode so a no-op plugin can round-trip
// the Rust AST without adding internal fields to the public ESTree nodes.
export function createRoundtripMetadata(options) {
  return {
    parameterSpans: options?.parameterSpans ? new WeakMap() : undefined,
    bindingEnds: options?.bindingEnds ? { index: undefined, data: undefined } : undefined,
    pureCalls: options?.pureCalls ? new WeakSet() : undefined,
  };
}
