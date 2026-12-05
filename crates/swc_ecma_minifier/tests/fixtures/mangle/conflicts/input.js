function f(first) {
  { let block = 1; var hoisted = 2; use(block, hoisted); }
  (function (param = 1) { var local; use(param, local); })();
  try {} catch ([caught = 1]) { let local = 2; use(caught, local); }
  return first;
}
