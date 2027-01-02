import { _define_property } from "./_define_property.js";
import { _private_storage } from "./_private_storage.js";
import { _set_function_name } from "./_set_function_name.js";
import { _to_property_key } from "./_to_property_key.js";

function decorate(list, target, name, descriptor) {
  const isClass = name === void 0;
  if (typeof Reflect.decorate === "function") {
    return isClass ? Reflect.decorate(list, target) : Reflect.decorate(list, target, name, descriptor);
  }
  let result = isClass ? target : descriptor;
  for (let i = list.length - 1; i >= 0; i--) {
    const decorator = list[i];
    if (decorator) {
      const value = isClass ? decorator(result) : decorator(target, name, result);
      if (value != null) result = value;
    }
  }
  return result;
}

// Computed names belong to class evaluation. The decorator expressions
// themselves run after static initialization, in instance, static, class order.
export function _legacy_decorators() {
  const members = [];
  const accessors = [];
  let binding;
  return {
    get value() {
      if (binding === void 0) throw new ReferenceError("Class accessed before initialization");
      return binding;
    },
    name(position) {
      return members[position].name;
    },
    member(position, kind, isStatic, key) {
      const name = _to_property_key(key);
      const entry = members[position] = { kind, name, isStatic };
      if (kind === "accessor") accessors.push(entry);
      return name;
    },
    prepare(cls) {
      binding = cls;
      for (const member of accessors) {
        const data = member.data = _private_storage();
        Object.defineProperty(member.isStatic ? cls : cls.prototype, member.name, {
          configurable: true,
          get() { return data.ref(this).value; },
          set(value) { data.ref(this).value = value; },
        });
      }
      return cls;
    },
    start() {},
    field(position, receiver, value, useSet, inferName) {
      const { name, data } = members[position];
      if (inferName) _set_function_name(value, name);
      if (data) data.install(receiver, { value, writable: true });
      else if (useSet) receiver[name] = value;
      else _define_property(receiver, name, value);
    },
    finish(cls) {
      return cls;
    },
    apply(position, list) {
      const { kind, name, isStatic } = members[position];
      const target = isStatic ? binding : binding.prototype;
      const descriptor = kind === "field" ? void 0 : Object.getOwnPropertyDescriptor(target, name);
      const result = decorate(list, target, name, descriptor);
      if (result) Object.defineProperty(target, name, result);
    },
    replace(list) {
      binding = decorate(list, binding);
      return binding;
    },
  };
}
