export function member(f) {
  var o;
  o = f();
  o.p = 1;
  return o;
}
export function call(y) {
  var x;
  x = y, x.a();
  return x;
}
export function test(f) {
  var a;
  a = f();
  if (a) return 1;
  return a;
}
export function comparison(callback) {
  var v;
  v = callback();
  if (v === false) return 1;
  return v;
}
export function compound(x) {
  x += 1;
  return x.toFixed();
}
export function proto(value) {
  var __proto__;
  __proto__ = value;
  return { __proto__ };
}
