import { _bind_method } from "./_bind_method.js";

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
      return _bind_method(read(key), receiver());
    },
  };
}
