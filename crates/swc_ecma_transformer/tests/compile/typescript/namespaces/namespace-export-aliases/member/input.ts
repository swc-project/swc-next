declare namespace N {
  enum E {
    A = 42,
  }
  import A = E.A;
  export { A as X };
}
enum G {
  A = N.X,
  B,
}
