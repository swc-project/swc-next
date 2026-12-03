export function outer(a, b) {
  var y = a();
  function h() { return y; }
  function g() { var y = b(); return h() + y; }
  return function f(h) { return g() + h; };
}
