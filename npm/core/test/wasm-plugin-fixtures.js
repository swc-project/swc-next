// Minimal PIC guests: dylink.0 with zero statics and an imported env.memory.
// Both export swc_guest_transform(input: i32). The first is a no-op; the
// second calls swc_provider_diagnostic_push(input, swc_plugin_get_options(0)).
const decode = text => Uint8Array.from(atob(text), c => c.charCodeAt(0));
export const noop = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEFAWABfwACDwEDZW52Bm1lbW9yeQIAAQMCAQAHFwETc3djX2d1ZXN0X3RyYW5zZm9ybQAACgQBAgAL");
export const diagnostic = decode("AGFzbQEAAAAADwhkeWxpbmsuMAEEAAAAAAEPA2ABfwF+YAJ/fgBgAX8AAlMDA2VudgZtZW1vcnkCAAEDZW52FnN3Y19wbHVnaW5fZ2V0X29wdGlvbnMAAAdzd2NfYXN0HHN3Y19wcm92aWRlcl9kaWFnbm9zdGljX3B1c2gAAQMCAQIHFwETc3djX2d1ZXN0X3RyYW5zZm9ybQACCgwBCgAgAEEAEAAQAQs=");

export const descriptor = (name, source = noop) => ({ name, trusted: true, source });
export const message = (severity, message) => ({ severity, message, span: { start: 0, end: 0 }, labels: [] });
