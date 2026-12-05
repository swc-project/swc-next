function f() {
  var a = g();
  x();
  var b = g(), c = g();
  var d = g(); var e = g();
  for (var i = 0, n = 2; i < n; i++) use(i);
  use(a, b, c, d, e);
}
