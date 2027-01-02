// A field gets its brand only after the initializer returns successfully.
// Private methods are branded together before any field is evaluated.
export function _private_brand() {
  const brands = [];
  return {
    add(slot, receiver, value) {
      let brand = brands[slot];
      if (!brand) brands[slot] = brand = new WeakSet();
      brand.add(receiver);
      return value;
    },
    has(slot, receiver) {
      if (Object(receiver) !== receiver) throw new TypeError("Expected an object");
      const brand = brands[slot];
      return brand !== void 0 && brand.has(receiver);
    },
  };
}
