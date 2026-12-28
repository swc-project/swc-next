export function createRoundtripMetadata(options) {
  return {
    parameterSpans: options?.parameterSpans ? new WeakMap() : undefined,
    bindingEnds: options?.bindingEnds ? { index: undefined, data: undefined } : undefined,
    pureCalls: options?.pureCalls ? new WeakSet() : undefined,
  };
}
