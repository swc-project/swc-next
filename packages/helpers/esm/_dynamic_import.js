import { _module_namespace } from "./_module_namespace.js";

export function _dynamic_import(load, specifier, interop, amd, options) {
  let name;
  try {
    name = `${specifier}`;
  } catch (error) {
    return Promise.reject(error);
  }
  const wrap = value => interop === "none" ? value : _module_namespace(value, interop === "node");
  if (amd) {
    return new Promise((resolve, reject) => {
      load([name], value => {
        try { resolve(wrap(value)); } catch (error) { reject(error); }
      }, reject);
    });
  }
  return Promise.resolve().then(() => wrap(options === void 0 ? load(name) : load(name, options)));
}
