function init() {
  this.mode = "prod";
  return true;
}
function readMode() {
  var result = init.call(globalThis);
  return [mode, result];
}
function load() {
  window["settings"] = {};
  return true;
}
function readSettings() {
  var result = load();
  return [settings, result];
}
function shadowed(window) {
  window.theme = "dark";
  return true;
}
function readTheme(obj) {
  var result = shadowed(obj);
  return [theme, result];
}
