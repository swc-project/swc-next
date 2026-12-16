const define = Object.defineProperty;
let observed = 0;
Object.defineProperty = function (object, key, descriptor) {
  if (key === "_ready") observed++;
  return define(object, key, descriptor);
};
export const state = {};
Object.defineProperty(state, "_ready", { value: true });
Object.defineProperty = define;
export const result = [observed, state._ready, Reflect.get({ _count: 2 }, "_count")];
const R = Reflect;
const defineNative = R.defineProperty;
export const defined = [];
R.defineProperty = function (object, key, descriptor) {
  defined.push(key);
  return defineNative(object, key, descriptor);
};
const target = {};
Reflect.defineProperty(target, "_wrapped", { value: true });
R.defineProperty = defineNative;
export const wrapped = target._wrapped;
const hasOwnNative = Object.hasOwn;
export const checked = [];
Object.assign(Object, {
  hasOwn(object, key) {
    checked.push(key);
    return hasOwnNative(object, key);
  },
});
export const owned = Object.hasOwn({ _name: 5 }, "_name");
Object.assign(Object, { hasOwn: hasOwnNative });
const hasNative = Reflect.has;
export const queried = [];
const has = (object, key) => (queried.push(key), hasNative(object, key));
Object.assign(R, { has });
export const found = Reflect.has({ _flag: 6 }, "_flag");
Object.assign(R, { has: hasNative });
const describeNative = Object.getOwnPropertyDescriptor;
export const described = [];
const describeOverride = {
  getOwnPropertyDescriptor(object, key) {
    described.push(key);
    return describeNative(object, key);
  },
};
Object.assign(Object, describeOverride);
export const size = Object.getOwnPropertyDescriptor({ _size: 7 }, "_size").value;
const deleteNative = Reflect.deleteProperty;
export const deleted = [];
define(Reflect, "deleteProperty", {
  value(object, key) {
    deleted.push(key);
    return deleteNative(object, key);
  },
});
export const removed = Reflect.deleteProperty({ _gone: 8 }, "_gone");
const setNative = Reflect.set;
export const assigned = [];
Reflect.defineProperty(R, "set", {
  value(object, key, value) {
    assigned.push(key);
    return setNative(object, key, value);
  },
});
const store = {};
Reflect.set(store, "_value", 9);
export const stored = store._value;
const describeOwnNative = Reflect.getOwnPropertyDescriptor;
export const inspected = [];
Object.defineProperties(R, {
  getOwnPropertyDescriptor: {
    value(object, key) {
      inspected.push(key);
      return describeOwnNative(object, key);
    },
  },
});
export const seen = Reflect.getOwnPropertyDescriptor({ _seen: 10 }, "_seen").value;
