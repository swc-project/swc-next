enum E {
  A = 1,
  B = ((A: number) => ++A)(2),
}
