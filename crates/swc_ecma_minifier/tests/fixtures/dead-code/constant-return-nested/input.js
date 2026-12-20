self.chunk = function (ctx) {
  class Store {}
  function off() { return false; }
  function isEnabled() {
    if ("TURBOPACK compile-time truthy", 1) { return off(); }
    return FLAG;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run });
};
