self.chunk = function (ctx) {
  class Store {}
  const enabled = 1;
  function isEnabled() {
    if (enabled) return false;
    return FLAG;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run });
};
