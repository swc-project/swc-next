export function between(f) {
  var a = f();
  g();
  return a;
}
export function global(f) {
  var a = f();
  return g(a);
}
export function getter(f, o) {
  var a = f();
  return o.m(a);
}
export function branch(f, c) {
  var a = f();
  return c ? a : 0;
}
export function loop(f) {
  var a = f();
  while (c()) g(a);
}
export function closure(f) {
  var a = f();
  return () => a;
}
export function callee(o) {
  var m = o.m;
  return m();
}
export function deleted(f) {
  var a = f();
  return delete a.b;
}
export function pureBranch(c) {
  var m = [1];
  return c && m;
}
export function memberTarget(b) {
  var f;
  f = b;
  f[b] = 0;
  return f;
}
