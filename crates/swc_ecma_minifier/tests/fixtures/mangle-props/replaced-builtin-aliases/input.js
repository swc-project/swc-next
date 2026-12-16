const api = typeof Reflect === "object" ? Reflect : Object;
const defineOwn = api.defineProperty;
export const patched = [];
api.defineProperty = function (object, key, descriptor) {
  patched.push(key);
  return defineOwn(object, key, descriptor);
};
const flags = {};
Reflect.defineProperty(flags, "_patched", { value: true });
export const flagged = flags._patched;
