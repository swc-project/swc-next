class A {
  static #s = 1;
  static has(v) {
    return #s in v;
  }
}
