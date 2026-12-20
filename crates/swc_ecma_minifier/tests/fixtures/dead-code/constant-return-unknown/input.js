self.chunk = function (ctx) {
  class Store {}
  function isEnabled() {
    if (FLAG) return false;
    return true;
  }
  function run(x) {
    if (isEnabled()) new Store();
    return x;
  }
  ctx.s({ run });
};
