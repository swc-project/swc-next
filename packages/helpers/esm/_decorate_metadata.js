export function _decorate_metadata(name, type) {
  if (typeof Reflect.metadata === "function") return Reflect.metadata(name, type);
}
