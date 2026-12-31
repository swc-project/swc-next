// An ordinary property group following a spread defines accessors without
// reading them. Keep the prototype available to methods that use super.
export function _object_spread_props(target, props) {
  const proto = Object.getPrototypeOf(props);
  if (proto !== Object.prototype) {
    Object.setPrototypeOf(target, proto);
  } else {
    Object.setPrototypeOf(props, Object.getPrototypeOf(target));
  }
  for (const key of Reflect.ownKeys(props)) {
    const desc = Object.getOwnPropertyDescriptor(props, key);
    if (desc.get && !desc.set) delete desc.set;
    if (desc.set && !desc.get) delete desc.get;
    Object.defineProperty(target, key, desc);
  }
  return target;
}
