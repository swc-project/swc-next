function run(x) {
  class Store {}
  function isEnabled() {
    if (true) {
      if (false) return FLAG;
    }
    return false;
  }
  if (isEnabled()) new Store();
  return x;
}
