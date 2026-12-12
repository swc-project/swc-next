enum E {
  A = 42,
}
enum F {
  A = E?.["A"],
  B,
}
