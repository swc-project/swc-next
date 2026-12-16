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
const hasOwnNative = Object.hasOwn;
const { defineProperty: define } = Object;
export const checked = [];
define(Object, "hasOwn", {
  value(object, key) {
    checked.push(key);
    return hasOwnNative(object, key);
  },
});
export const owned = Object.hasOwn({ _owned: true }, "_owned");
const hasOwnBefore = Object.hasOwn;
export const counted = [];
Reflect.set(Object, "hasOwn", (object, key) => {
  counted.push(key);
  return hasOwnBefore(object, key);
});
export const ready = Object.hasOwn({ _ready: true }, "_ready");
const defineNative = Object.defineProperty;
const install = defineNative;
install(Reflect, "has", { value: (object, key) => key === "_installed" });
export const installed = Reflect.has({ _installed: true }, "_installed");
