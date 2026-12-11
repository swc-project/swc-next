const obj = {
  get [(() => {
    enum E {
      A = x,
      B,
    }
    return E.B;
  })()]() {
    return 0;
  },
};
const x = 42;
