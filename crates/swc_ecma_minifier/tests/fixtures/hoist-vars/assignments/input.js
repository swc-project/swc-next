function f(o) {
  var a = g();
  x();
  var b = g();
  for (var i = 0; i < 2; i++) use(i);
  for (var k in o) use(k);
  for (var v of o) use(v);
  if (a) { var c = g(); x(); use(c); }
  return [a, b];
}
