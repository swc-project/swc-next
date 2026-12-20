function run(x) {
  class Store {}
  const isEnabled = () => {
    if (true) return false;
    return FLAG;
  };
  if (isEnabled()) new Store();
  return x;
}
