export function createRoundtripMetadata(options) {
  return {
    parameterSpans: options?.parameterSpans ? new WeakMap() : undefined,
    pureCalls: options?.pureCalls ? new WeakSet() : undefined,
  };
}
