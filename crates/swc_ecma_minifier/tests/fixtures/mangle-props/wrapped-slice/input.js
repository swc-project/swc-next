const keys = ["_name"];
const nativeSlice = Array.prototype.slice;
export let receiver;
Array.prototype.slice = function (...args) {
  receiver = this[0];
  return nativeSlice.apply(this, args);
};
const copy = keys.slice();
export const json = JSON.stringify({ _name: 1, _hash: 2 }, copy);
