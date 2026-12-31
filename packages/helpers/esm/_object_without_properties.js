import { _object_spread } from "./_object_spread.js";

export function _object_without_properties(source, excluded, noSymbols) {
  if (source === null || source === void 0) {
    throw new TypeError("Cannot destructure null or undefined");
  }
  return _object_spread({}, source, excluded, noSymbols);
}
