self.chunk = function (ctx) {
  class Store {}
  function run(x) {
    if ((function () { if (true) return false; return FLAG; })()) new Store();
    return x;
  }
  ctx.s({ run });
};
