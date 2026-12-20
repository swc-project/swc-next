function run(x) {
  class Store {}
  const debug = false;
  function isEnabled(value) {
    if (true) return value;
    return FLAG;
  }
  if (isEnabled(debug)) new Store();
  return x;
}
