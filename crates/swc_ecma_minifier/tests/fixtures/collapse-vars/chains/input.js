export function declarators(x) {
  var a = x();
  var b = a.y;
  return b.z;
}
export function order(f, g) {
  var a = f(), b = g();
  return [a, b];
}
export function statements(f, g) {
  var a = f();
  var b = g(a);
  return b.c;
}
