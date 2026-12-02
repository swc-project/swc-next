function f(
  a: A,
  // @ts-expect-error
):
  First | (
    Second
    // fallback
  ) {
  return a;
}
