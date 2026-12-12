function f(Infinity: number) {
  enum E {
    A = Infinity,
  }
  return E.A;
}
