// Minimal Wasm plugins: dylink.0 with zero statics and an imported env.memory.
// All export swc_guest_transform(input: i32). The first is a no-op; the
// second calls swc_provider_diagnostic_push(input, swc_plugin_get_options(0)).
const decode = text => Uint8Array.from(atob(text), c => c.charCodeAt(0));
export const noop = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEFAWABfwACDwEDZW52Bm1lbW9yeQIAAQMCAQAHFwETc3djX2d1ZXN0X3RyYW5zZm9ybQAACgQBAgAL");
export const diagnostic = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEPA2ABfwF+YAJ/fgBgAX8AAlMDA2VudgZtZW1vcnkCAAEDZW52FnN3Y19wbHVnaW5fZ2V0X29wdGlvbnMAAAdzd2NfYXN0HHN3Y19wcm92aWRlcl9kaWFnbm9zdGljX3B1c2gAAQMCAQIHFwETc3djX2d1ZXN0X3RyYW5zZm9ybQACCgwBCgAgAEEAEAAQAQs=");

// The guest grows memory and checks that realloc preserves its data before emitting its options.
export const growingDiagnostic = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEjBmABfwF+YAJ/fgBgAn9/AX9gBH9/f38Bf2ADf39/AGABfwACvQEGA2VudgZtZW1vcnkCAAEDZW52FnN3Y19wbHVnaW5fZ2V0X29wdGlvbnMAAAdzd2NfYXN0HHN3Y19wcm92aWRlcl9kaWFnbm9zdGljX3B1c2gAAQdzd2NfYXN0F3N3Y19wcm92aWRlcl9oZWFwX2FsbG9jAAIHc3djX2FzdBlzd2NfcHJvdmlkZXJfaGVhcF9yZWFsbG9jAAMHc3djX2FzdBlzd2NfcHJvdmlkZXJfaGVhcF9kZWFsbG9jAAQDAgEFBxcBE3N3Y19ndWVzdF90cmFuc2Zvcm0ABQpGAUQBAX9BAUAAQX9GBEAAC0EIQQQQAiIBQfsANgIAIAFBCEEEQRAQAyIBKAIAQfsARwRAAAsgAUEQQQQQBCAAQQAQABABCw==");

// The guest compares filename bytes with the plain ASCII filename serialized as a JSON string.
export const checkFilename = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEKAmABfwF+YAF/AAJZAwNlbnYGbWVtb3J5AgABA2VudhZzd2NfcGx1Z2luX2dldF9vcHRpb25zAAAHc3djX2FzdCJzd2NfcHJvdmlkZXJfbWV0YWRhdGFfZ2V0X2ZpbGVuYW1lAAADAgEBBxcBE3N3Y19ndWVzdF90cmFuc2Zvcm0AAgpTAVECAn4BfyAAEAEiAUIgiKchA0EAEAAiAkIgiKdBAmsgA0cEQAALAkADQCADRQ0BIANBAWshAyABpyADai0AACACpyADai0AAUcEQAALDAALCws=");

// The constructor reads the options once and the transform emits them as a diagnostic.
export const constructorDiagnostic = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAESBGABfwF+YAJ/fgBgAABgAX8AAlMDA2VudgZtZW1vcnkCAAEDZW52FnN3Y19wbHVnaW5fZ2V0X29wdGlvbnMAAAdzd2NfYXN0HHN3Y19wcm92aWRlcl9kaWFnbm9zdGljX3B1c2gAAQMDAgIDBgYBfgFCAAsHKwIRX193YXNtX2NhbGxfY3RvcnMAAhNzd2NfZ3Vlc3RfdHJhbnNmb3JtAAMKEwIIAEEAEAAkAAsIACAAIwAQAQs=");

// The guest replaces the input AST with an empty program in the same arena and source.
export const replacementAst = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEcBWABfwF+YAN/f38Bf2ACf34Bf2ACf38AYAF/AALzAQcDZW52Bm1lbW9yeQIAAQdzd2NfYXN0F3N3Y19wcm92aWRlcl9hc3Rfc291cmNlAAAHc3djX2FzdBhzd2NfcHJvdmlkZXJfaW5wdXRfc3BsaXQAAAdzd2NfYXN0GHN3Y19wcm92aWRlcl9hc3RfY3R4X25ldwABB3N3Y19hc3Qcc3djX3Byb3ZpZGVyX2FzdF9uZXdfcHJvZ3JhbQACB3N3Y19hc3QZc3djX3Byb3ZpZGVyX2FzdF9zZXRfcm9vdAADB3N3Y19hc3Qmc3djX3Byb3ZpZGVyX2FzdF9jdHhfYWRvcHRfcmVwbGFjZW1lbnQAAwMCAQQHFwETc3djX2d1ZXN0X3RyYW5zZm9ybQAGCjQBMgICfgF/IAAQASIBpxAAIgKnIAJCIIinIAFCIIinEAIhAyADIANCABADEAQgACADEAUL");

// The deferred __wasm_call_ctors traps during binding, after JS instantiation.
export const trappingConstructor = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEIAmAAAGABfwACDwEDZW52Bm1lbW9yeQIAAQMDAgABBysCEV9fd2FzbV9jYWxsX2N0b3JzAAATc3djX2d1ZXN0X3RyYW5zZm9ybQABCggCAwAACwIACw==");

// The transform body consists of an explicit unreachable instruction.
export const trappingTransform = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEFAWABfwACDwEDZW52Bm1lbW9yeQIAAQMCAQAHFwETc3djX2d1ZXN0X3RyYW5zZm9ybQAACgUBAwAACw==");

export const descriptor = (name, source = noop) => ({ name, trusted: true, source });
export const message = (severity, message) => ({ severity, message, span: { start: 0, end: 0 }, labels: [] });
