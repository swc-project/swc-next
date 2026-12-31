import { _define_property } from "./_define_property.js";
import { _super_reference } from "./_super_reference.js";
import { _private_storage } from "./_private_storage.js";
import { _to_property_key } from "./_to_property_key.js";
import { _set_function_name } from "./_set_function_name.js";

function callable(value, label) {
  if (typeof value !== "function") throw new TypeError(label + " must be a function");
  return value;
}

function run(list, receiver) {
  for (const fn of list) Reflect.apply(fn, receiver, []);
}

function accessFor(member, slot) {
  const { kind, name, id } = member;
  const privateSlot = id === null ? null : slot(id);
  const access = {
    has: privateSlot ? obj => privateSlot.has(obj) : obj => name in obj,
  };
  if (kind !== "setter") {
    access.get = privateSlot ? obj => privateSlot.ref(obj).value : obj => obj[name];
  }
  if (kind === "setter" || kind === "field" || kind === "accessor") {
    access.set = privateSlot
      ? (obj, value) => { privateSlot.ref(obj).value = value; }
      : (obj, value) => { obj[name] = value; };
  }
  return access;
}

function apply(decorators, target, context, initializers, replace) {
  for (let i = decorators.length - 1; i >= 0; i--) {
    const decorator = callable(decorators[i], "A decorator");
    let active = true;
    const current = Object.assign({}, context, {
      addInitializer(fn) {
        if (!active) throw new TypeError("attempted to call addInitializer after decoration was finished");
        initializers.push(callable(fn, "An initializer"));
      },
    });
    if (context.access) current.access = Object.assign({}, context.access);
    const value = decorator(target, current);
    active = false;
    if (value !== void 0) target = replace(target, value, context.kind);
  }
  return target;
}

function replaceFunction(_, value, kind) {
  if (typeof value !== "function") {
    const label = kind === "getter" || kind === "setter" ? "method" : kind;
    throw new TypeError(label + " decorators must return a function or undefined");
  }
  return value;
}

function decorate(member, cls, slot, methods, metadata, initializers) {
  const { kind, name, id, decorators, extra, transforms } = member;
  const owner = member.static ? cls : cls.prototype;
  const context = {
    kind, name, static: member.static, private: id !== null,
    access: accessFor(member, slot), metadata,
  };
  if (kind === "field") {
    apply(decorators, void 0, context, extra, (_, init) => { transforms.push(replaceFunction(null, init, kind)); });
    return;
  }
  if (kind === "accessor") {
    const data = member.data = _private_storage();
    const original = {
      get() { return data.ref(member.static ? member.receiver : this).value; },
      set(value) { data.ref(member.static ? member.receiver : this).value = value; },
    };
    _set_function_name(original.get, name, "get");
    _set_function_name(original.set, name, "set");
    const pair = apply(decorators, original, context, extra, (current, result) => {
      if (result === null || typeof result !== "object") {
        throw new TypeError("accessor decorators must return an object with get, set, or init properties or undefined");
      }
      const { get, set, init } = result;
      if (init !== void 0) transforms.push(callable(init, "accessor.init"));
      return {
        get: get === void 0 ? current.get : callable(get, "accessor.get"),
        set: set === void 0 ? current.set : callable(set, "accessor.set"),
      };
    });
    const descriptor = { get: pair.get, set: pair.set, configurable: id === null };
    if (id === null) Object.defineProperty(owner, name, descriptor);
    else {
      const storage = slot(id);
      storage.descriptor = descriptor;
      methods.push({ slot: storage, static: member.static });
    }
    return;
  }
  const desc = id === null ? Object.getOwnPropertyDescriptor(owner, name) : slot(id).descriptor;
  const key = kind === "getter" ? "get" : kind === "setter" ? "set" : "value";
  desc[key] = apply(decorators, desc[key], context, initializers, replaceFunction);
  if (id === null) Object.defineProperty(owner, name, desc);
}

// A native class holds only its last descriptor for a key. Applying both
// decorators to that descriptor would silently decorate the wrong method.
// Getters and setters can share a descriptor, including symbol keys.
function checkDescriptor(member, seen) {
  if (member.id !== null || member.kind === "field") return;
  const { kind, name } = member;
  const parts = kind === "getter" ? 1 : kind === "setter" ? 2 : 3;
  const prior = seen.get(name) || 0;
  if (prior & parts) {
    const prefix = parts === 1 ? "get " : parts === 2 ? "set " : "";
    const key = typeof name === "symbol" ? "[" + (name.description || "") + "]" : name;
    throw new TypeError("Decorating two elements with the same name (" + prefix + key + ") is not supported yet");
  }
  seen.set(name, prior | parts);
}

// Each expression is evaluated at its source position. Application groups
// and initializer queues have different ordering rules.
export function _decorators(classDecorators) {
  const groups = [[], [], [], []];
  const fields = [];
  const instance = [];
  const statics = [];
  const classes = [];
  let storage;
  let binding;
  return {
    get value() {
      if (binding === void 0) throw new ReferenceError("Class accessed before initialization");
      return binding;
    },
    superRef(receiver, key) {
      return _super_reference(
        key => Reflect.get(Object.getPrototypeOf(binding), key, receiver),
        (key, value) => {
          if (!Reflect.set(Object.getPrototypeOf(binding), key, value, receiver)) {
            throw new TypeError("Cannot set inherited property");
          }
        },
        () => receiver,
        _to_property_key(key)
      );
    },
    name(position) {
      return fields[position].name;
    },
    member(position, kind, isStatic, id, decorators, key) {
      const name = _to_property_key(key);
      const entry = { kind, name, static: isStatic, id, decorators, extra: [], transforms: [] };
      const field = kind === "field" || kind === "accessor";
      groups[(isStatic ? 0 : 1) + (kind === "field" ? 2 : 0)].push(entry);
      if (field) fields[position] = entry;
      return name;
    },
    prepare(cls, slot, methods) {
      storage = slot;
      const symbol = Symbol.metadata || Symbol.for("Symbol.metadata");
      const base = Object.getPrototypeOf(cls);
      const metadata = Object.create(base && base[symbol] || null);
      for (const group of groups) {
        if (group.length > 1) {
          const seen = new Map();
          for (const member of group) checkDescriptor(member, seen);
        }
        for (const member of group) {
          decorate(member, cls, slot, methods, metadata, member.static ? statics : instance);
        }
      }
      const result = apply(classDecorators, cls, {
        kind: "class", name: cls.name, metadata,
      }, classes, replaceFunction);
      Object.defineProperty(result, symbol, { value: metadata, configurable: true, writable: true });
      binding = result;
      return result;
    },
    start(receiver, isStatic) {
      run(isStatic ? statics : instance, receiver);
    },
    field(position, receiver, value, useSet, inferName) {
      const { name, id, data, transforms, extra } = fields[position];
      if (data && fields[position].static) fields[position].receiver = receiver;
      if (inferName) _set_function_name(value, name);
      for (let i = transforms.length - 1; i >= 0; i--) {
        value = Reflect.apply(transforms[i], receiver, [value]);
      }
      if (data) data.install(receiver, { value, writable: true });
      else if (id !== null) storage(id).install(receiver, { value, writable: true });
      else if (useSet) receiver[name] = value;
      else _define_property(receiver, name, value);
      run(extra, receiver);
    },
    finish(cls) {
      run(classes, cls);
      return cls;
    },
  };
}
