export function f(a, b) {
  const level = "info";
  console[level](b());
  console[a].call(console, b());
  return a;
}
