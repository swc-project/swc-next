class C {
  value = (() => {
    enum E {
      A = x,
      B,
    }
    return E.B;
  })();
}
const x = 42;
