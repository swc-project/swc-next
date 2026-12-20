self.chunk = function (ctx) {
  class Store {}
  function isEnabled() {
    g();
    return false;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run });
};
