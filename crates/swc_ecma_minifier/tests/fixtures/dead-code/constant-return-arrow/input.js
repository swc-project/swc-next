self.chunk = function (ctx) {
  class Store {}
  function run(x) {
    if ((x => { if (true) return x; return FLAG; })(false)) new Store();
    return x;
  }
  ctx.s({ run });
};
