self.chunk = function (ctx) {
  class Store {}
  function isEnabled() {
    if (true) return false;
    return FLAG;
  }
  function getStore() {
    if (!isEnabled()) return undefined;
    return new Store();
  }
  ctx.s({ run: () => getStore() });
};
