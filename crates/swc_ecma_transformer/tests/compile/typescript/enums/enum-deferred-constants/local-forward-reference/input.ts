function f() {
  enum E {
    A = x,
    B,
  }
  const x = 42;
  return E.B;
}
