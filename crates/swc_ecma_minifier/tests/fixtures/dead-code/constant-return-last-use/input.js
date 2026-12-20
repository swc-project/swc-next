function demo() {
  const isEnabled = () => {
    if (true) return false;
    return FLAG;
  };
  if (false) register(isEnabled);
  class Store {}
  if (isEnabled()) new Store();
}
