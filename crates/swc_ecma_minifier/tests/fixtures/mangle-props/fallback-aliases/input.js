let hasOwn = Object.hasOwn;
if (!hasOwn) hasOwn = Function.call.bind(Object.prototype.hasOwnProperty);
export const state = { _ready: true, _pending: false };
export const ready = hasOwn(state, "_ready");
const has = Object.hasOwn || ((object, key) => Object.prototype.hasOwnProperty.call(object, key));
export const options = { _debug: true };
export const debug = has(options, "_debug");
export const pending = state._pending;
