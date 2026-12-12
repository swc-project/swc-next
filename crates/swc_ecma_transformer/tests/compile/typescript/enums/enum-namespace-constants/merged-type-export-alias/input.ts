enum E {
  A = 1,
}
declare namespace E {
  interface T {}
  export { T as A };
}
enum F {
  X = E.A,
  Y = E["A"],
}
