self.chunk = function (ctx) {
  class Store {}
  function isEnabled() {
    if (true) return false;
    return FLAG;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  function other(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run, other });
};
