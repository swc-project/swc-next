async function g() {
  x = (/* outer */ a + (/* inner */ await (value
  // tail
  ))) satisfies T;
}
