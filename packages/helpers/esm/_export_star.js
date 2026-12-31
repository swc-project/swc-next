// Explicit exports take precedence. Ambiguous names from different
// wildcard sources do not become properties of the exporting module.
// System.register receives updates through a callback and supplies its
// explicitly exported names. Object-based modules use live getters by default.
export function _export_star(target, sources, explicit, constant) {
  const reserved = explicit && new Set(explicit);
  const owners = new Map();
  for (const source of sources) {
    if (source == null) continue;
    for (const name of Object.keys(source)) {
      if (name === "default" || name === "__esModule") continue;
      if (reserved ? reserved.has(name) : Object.prototype.hasOwnProperty.call(target, name)) continue;
      const prior = owners.get(name);
      owners.set(name, prior === void 0 || prior === source ? source : null);
    }
  }
  for (const [name, source] of owners) {
    if (source === null) continue;
    if (reserved) {
      target(name, source[name]);
    } else if (constant) {
      Object.defineProperty(target, name, {
        enumerable: true,
        configurable: true,
        writable: true,
        value: source[name],
      });
    } else {
      Object.defineProperty(target, name, { enumerable: true, get: () => source[name] });
    }
  }
}
