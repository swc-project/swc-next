import { _object_spread } from "./_object_spread.js";
import { _object_spread_props } from "./_object_spread_props.js";
import { _set_function_name } from "./_set_function_name.js";
import { _to_property_key } from "./_to_property_key.js";

// A method keeps its original [[HomeObject]] for its entire lifetime.
// Save its descriptor, then install it on that same object when its
// property key is evaluated in the original sequence of definitions.
export function _object_spread_home(target, assign) {
  const methods = [];
  for (const key of Reflect.ownKeys(target)) {
    methods.push(Object.getOwnPropertyDescriptor(target, key));
    delete target[key];
  }
  let next = 0;
  return {
    value: target,
    spread(source) {
      if (assign) Object.assign(target, source);
      else _object_spread(target, source);
      return this;
    },
    props(source) {
      _object_spread_props(target, source);
      return this;
    },
    method(name) {
      const key = _to_property_key(name);
      const desc = methods[next++];
      if (desc.get) {
        delete desc.set;
        _set_function_name(desc.get, key, "get");
      } else if (desc.set) {
        delete desc.get;
        _set_function_name(desc.set, key, "set");
      } else {
        _set_function_name(desc.value, key);
      }
      Object.defineProperty(target, key, desc);
      return this;
    },
  };
}
