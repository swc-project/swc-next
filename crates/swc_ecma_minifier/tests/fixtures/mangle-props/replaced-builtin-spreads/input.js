const hasOwnNative = Object.hasOwn;
export const checked = [];
const override = {
  hasOwn(object, key) {
    checked.push(key);
    return hasOwnNative(object, key);
  },
};
Object.assign(Object, { ...override });
export const owned = Object.hasOwn({ _ready: 1 }, "_ready");
export const other = { _count: 2 }._count;
