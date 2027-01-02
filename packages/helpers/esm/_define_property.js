// Public fields define an own property even when a prototype has a setter.
export function _define_property(receiver, name, value) {
  Object.defineProperty(receiver, name, {
    value,
    enumerable: true,
    configurable: true,
    writable: true,
  });
  return value;
}
