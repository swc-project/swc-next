export function build(replace) {
  class Item {
    clone() { return make(); }
  }
  function make() { return new Item(); }
  Item = replace(Item);
  return new Item();
}
export function stable() {
  class Item {
    clone() { return make(); }
  }
  function make() { return new Item(); }
  return new Item();
}
