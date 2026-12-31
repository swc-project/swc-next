const babel = new WeakMap();
const node = new WeakMap();

// Namespace views retain live properties and stable identity. A Node default
// import always refers to the original module.exports value.
export function _module_namespace(value, nodeInterop) {
  if (!nodeInterop && value && value.__esModule) return value;
  const object = Object(value) === value;
  const cache = nodeInterop ? node : babel;
  if (object && cache.has(value)) return cache.get(value);

  const ns = Object.create(null);
  Object.defineProperty(ns, "default", { enumerable: true, value });
  if (object) {
    for (const key of Object.keys(value)) {
      if (key === "default" || key === "__esModule") continue;
      Object.defineProperty(ns, key, { enumerable: true, get: () => value[key] });
    }
    cache.set(value, ns);
  }
  return ns;
}
