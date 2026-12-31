let next = 0;

// The default keeps each private name off the receiver. The two explicit
// assumptions allow a non-enumerable string key or a unique symbol instead.
export function _private_storage(mode) {
  const entries = mode ? null : new WeakMap();
  const key = mode === 1 ? "__private_" + next++ : mode === 2 ? Symbol() : void 0;

  function has(receiver) {
    if (Object(receiver) !== receiver) throw new TypeError("Expected an object");
    return entries ? entries.has(receiver) : Object.prototype.hasOwnProperty.call(receiver, key);
  }
  function check(receiver) {
    if (!has(receiver)) throw new TypeError("Cannot access a private member");
    if (entries) return entries.get(receiver);
  }
  function get(receiver) {
    const desc = check(receiver);
    if (!entries) return receiver[key];
    if ("value" in desc) return desc.value;
    if (desc.get) return Reflect.apply(desc.get, receiver, []);
    throw new TypeError("Private accessor has no getter");
  }
  return {
    has,
    install(receiver, desc) {
      if (has(receiver)) throw new TypeError("Private member already initialized");
      if (entries) entries.set(receiver, desc);
      else Object.defineProperty(receiver, key, desc);
    },
    ref(receiver) {
      // Delay the brand check until GetValue/PutValue. In a simple assignment
      // the right-hand side runs before a private write can throw.
      return {
        get value() { return get(receiver); },
        set value(value) {
          const desc = check(receiver);
          if (!entries) receiver[key] = value;
          else if (desc.writable) desc.value = value;
          else if (desc.set) Reflect.apply(desc.set, receiver, [value]);
          else throw new TypeError("Private member is not writable");
        },
        get method() {
          const fn = get(receiver);
          if (fn === null || fn === void 0) return fn;
          return (...args) => Reflect.apply(fn, receiver, args);
        },
      };
    },
  };
}
