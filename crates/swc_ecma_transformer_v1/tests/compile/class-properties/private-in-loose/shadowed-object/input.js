class A {
  #x = 1;
  static has(Object, v) {
    return #x in v;
  }
}
