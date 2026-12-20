self.chunk = function (ctx) {
  class Store {}
  function isEnabled() {
    return false;
    return FLAG;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run });
};
