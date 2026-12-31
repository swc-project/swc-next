export function _tagged_template(cooked, raw, mutable) {
  if (mutable) {
    cooked.raw = raw;
    return cooked;
  }
  Object.defineProperty(cooked, "raw", { value: Object.freeze(raw) });
  return Object.freeze(cooked);
}
