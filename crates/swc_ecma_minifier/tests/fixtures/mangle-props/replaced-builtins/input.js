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
