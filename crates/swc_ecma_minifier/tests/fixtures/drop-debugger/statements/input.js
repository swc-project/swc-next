debugger;
function f(a) {
  if (a) debugger;
  else a();
  for (;;) debugger;
  return a;
}
