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
