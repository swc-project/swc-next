function run(x) {
  class Store {}
  const debug = false;
  function isEnabled() {
    if (true) return debug;
    return FLAG;
  }
  if (isEnabled()) new Store();
  return x;
}
