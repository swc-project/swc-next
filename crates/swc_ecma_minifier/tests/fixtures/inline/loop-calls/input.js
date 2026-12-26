export function a(items) {
  const debug = false;
  function isDebug() { return debug; }
  for (const item of items) show(item, isDebug());
}
export function b(items) {
  function noop() {}
  for (const item of items) show(item, noop());
}
export function c(items) {
  function limit() { return "a long string that is written only once"; }
  while (items.next()) show(limit(log()));
}
export function d(items) {
  function now() { return Date.now(); }
  for (const item of items) show(item, now());
}
export function e(items) {
  function id(value) { return value; }
  for (const item of items) show(id(item));
}
export function f(items) {
  function self() { return 1; }
  for (const item of items) show(self);
}
export function g() {
  function pick(value) { return value; }
  show(pick() ? a() : b());
  show(pick(load()));
}
export function h() {
  function isDev() { return false; }
  return isDev(init());
}
export function i() {
  function id(value) { return value; }
  var state = load();
  return () => show(id(state), [state]);
}
export function j(register) {
  function id(value) { return value; }
  return { plugin: id(class { static { register(this.name); } }) };
}
export function k(register) {
  function id(value) { return value; }
  register(id(load()));
  return { plugin: id(class { static { register(this.name); } }) };
}
export function l() {
  function id(value) { return value; }
  if (check() && false) id();
  show(id(Infinity));
}
export function m() {
  function id(value) { return value; }
  show(id(NaN));
}
export function n() {
  function id(value) { return value; }
  show(id(typeof 1));
}
export const nested = (() => {
  function id(value) {
    return value;
  }
  return id(class { static { register(this.name); } });
})();
