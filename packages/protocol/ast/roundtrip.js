// PURE covers evaluation of the entire callee or tag, including inner builder
// calls. A visitor may mutate any of these nodes in place. The final call's
// arguments and template substitutions are evaluated even if it is removed.
class PureCalls {
  targets = new WeakMap();
  snapshots = new WeakMap();

  add(node) {
    const target = node.type === "TaggedTemplateExpression" ? node.tag : node.callee;
    this.targets.set(node, { type: node.type, optional: node.optional, target });
    this.record(target);
  }

  has(node) {
    const saved = this.targets.get(node);
    if (!saved || node.type !== saved.type || node.optional !== saved.optional) return false;
    const target = node.type === "TaggedTemplateExpression" ? node.tag : node.callee;
    return target === saved.target && this.unchanged(target);
  }

  record(value) {
    if (value === null || typeof value !== "object" || this.snapshots.has(value)) return;
    this.snapshots.set(value, Array.isArray(value) ? value.slice() : { ...value });
    for (const key of Object.keys(value)) this.record(value[key]);
  }

  unchanged(value) {
    if (value === null || typeof value !== "object") return true;
    const saved = this.snapshots.get(value);
    if (Array.isArray(value) && value.length !== saved.length) return false;
    for (const key of Object.keys(saved)) {
      if (value[key] !== saved[key] || !this.unchanged(saved[key])) return false;
    }
    return true;
  }
}

export function createRoundtripMetadata(options) {
  return {
    parameterSpans: options?.parameterSpans ? new WeakMap() : undefined,
    pureCalls: options?.pureCalls ? new PureCalls() : undefined,
  };
}
