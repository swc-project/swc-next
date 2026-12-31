import { _set_function_name } from "./_set_function_name.js";
import { _to_property_key } from "./_to_property_key.js";
import { _private_storage } from "./_private_storage.js";

// A class evaluation owns its computed keys, private state and initializer
// methods. Extract the methods before running user code. Their home objects
// still provide the original class's this/super semantics.
export function _class_fields(mode) {
  const instance = Symbol();
  const statics = Symbol();
  const keys = [];
  const methods = [];
  const slots = [];
  let initialize;

  function take(owner, key) {
    const descriptor = Object.getOwnPropertyDescriptor(owner, key);
    if (descriptor) delete owner[key];
    return descriptor && descriptor.value;
  }

  function slot(id) {
    return slots[id] || (slots[id] = _private_storage(mode));
  }

  function install(receiver, isStatic) {
    for (const method of methods) {
      if (method.static === isStatic) method.slot.install(receiver, method.descriptor);
    }
  }

  return {
    instance,
    statics,
    keys,
    key(id, value) {
      keys[id] = _to_property_key(value);
    },
    method(id, name, isStatic) {
      const storage = slot(id);
      if (!storage.key) {
        storage.key = Symbol(name);
        methods.push({ slot: storage, name, static: isStatic });
      }
      return storage.key;
    },
    add(id, receiver, value) {
      slot(id).install(receiver, { value, writable: true });
    },
    has(id, receiver) {
      return slot(id).has(receiver);
    },
    ref(id, receiver) {
      return slot(id).ref(receiver);
    },
    init(receiver, parameters) {
      install(receiver, false);
      if (initialize) Reflect.apply(initialize, receiver, parameters || []);
      return receiver;
    },
    finish(cls, name) {
      initialize = take(cls.prototype, instance);
      const run = take(cls, statics);
      for (const method of methods) {
        const owner = method.static ? cls : cls.prototype;
        const key = method.slot.key;
        const desc = Object.getOwnPropertyDescriptor(owner, key);
        delete owner[key];
        if (desc.value) {
          _set_function_name(desc.value, method.name);
          desc.writable = false;
        }
        if (desc.get) _set_function_name(desc.get, method.name, "get");
        if (desc.set) _set_function_name(desc.set, method.name, "set");
        desc.configurable = false;
        method.descriptor = desc;
      }
      if (name !== void 0 && Object.getOwnPropertyDescriptor(cls, "name").value === "") {
        _set_function_name(cls, name);
      }
      install(cls, true);
      if (run) Reflect.apply(run, cls, []);
      return cls;
    },
  };
}
