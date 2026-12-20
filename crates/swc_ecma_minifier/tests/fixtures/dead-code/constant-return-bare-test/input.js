function run(x) {
  class Store {}
  function isEnabled() {
    if (true) return;
    return FLAG;
  }
  if (isEnabled()) new Store();
  return x;
}
