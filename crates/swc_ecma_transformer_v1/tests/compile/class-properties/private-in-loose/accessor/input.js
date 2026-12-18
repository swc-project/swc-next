class A {
  get #g() {
    return 1;
  }
  static has(v) {
    return #g in v;
  }
}
