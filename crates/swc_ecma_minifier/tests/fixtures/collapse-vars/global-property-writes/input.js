function load() {
  globalThis.config = { v: 42 };
  return "loaded";
}
function main() {
  var result = load();
  return [config, result];
}
function install() {
  Object.defineProperty(globalThis, "mode", { value: "prod" });
  return true;
}
function readMode() {
  var result = install();
  return [mode, result];
}
function setValue() {
  Reflect.set(globalThis, "value", 1);
  return true;
}
function readValue() {
  var result = setValue();
  return [value, result];
}
globalThis.version = 7;
function readVersion() {
  var result = getVersion();
  return [version, result];
}
