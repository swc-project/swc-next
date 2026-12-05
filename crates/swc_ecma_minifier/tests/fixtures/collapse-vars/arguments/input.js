export function aliased(a, f) {
  var b = f(arguments);
  return [a, b];
}
export function plain(a, f) {
  var b = f();
  return [a, b];
}
