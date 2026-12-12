function f() {
  enum E {
    A = x,
    B,
  }
  return E.B;
}
const x = 42;
