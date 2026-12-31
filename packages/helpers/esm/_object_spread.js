// CopyDataProperties reads each value immediately after its enumerability
// check. Defining a data property also avoids invoking inherited setters.
export function _object_spread(target, source, excluded, noSymbols) {
  if (source === null || source === void 0) return target;
  const from = Object(source);
  const keys = noSymbols ? Object.getOwnPropertyNames(from) : Reflect.ownKeys(from);
  for (let i = 0; i < keys.length; i++) {
    const key = keys[i];
    if (excluded && excluded.indexOf(key) !== -1) continue;
    if (Object.prototype.propertyIsEnumerable.call(from, key)) {
      Object.defineProperty(target, key, {
        value: from[key],
        enumerable: true,
        configurable: true,
        writable: true,
      });
    }
  }
  return target;
}
