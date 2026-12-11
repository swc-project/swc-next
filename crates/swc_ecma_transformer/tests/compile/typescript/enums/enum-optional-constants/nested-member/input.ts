namespace N {
  export enum E {
    A = 42,
  }
}
enum F {
  A = N?.E.A,
  B,
}
