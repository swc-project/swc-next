self.chunk = function (ctx) {
  class Store {}
  function on() { if (true) return true; return FLAG; }
  function isEnabled() {
    if (on()) return false;
    return FLAG;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run });
};
