declare namespace N {
  enum E {
    A,
  }
}
enum F {
  X = N.E.A,
}
