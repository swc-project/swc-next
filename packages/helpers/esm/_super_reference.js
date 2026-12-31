// Keep super reads and writes in their lexical method. The call accessor
// captures a method before its arguments run and preserves the receiver.
export function _super_reference(read, write, receiver, key) {
  return {
    get value() {
      return read(key);
    },
    set value(value) {
      write(key, value);
    },
    get method() {
      const fn = read(key);
      if (fn === null || fn === void 0) return fn;
      const self = receiver();
      return (...args) => Reflect.apply(fn, self, args);
    },
  };
}
