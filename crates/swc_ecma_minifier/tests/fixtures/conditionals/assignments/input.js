function f(a, b) {
  var c;
  a ? c = b : c = 1;
  if (b) c = d(); else c = e();
  a ? c += 1 : c += 2;
  a ? c ||= 1 : c ||= 2;
  g() ? c += 1 : c += 2;
  return c;
}
x ? y = 1 : y = 2;
