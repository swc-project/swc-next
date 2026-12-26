export function a(x, y) {
  return [x, (y !== 1 || !x) && [log("a")]][0];
}
export function b(x, y) {
  return { v: x, w: (y !== 1 || !x) && [log("b")] }.v;
}
export function c(x, y) {
  return [x, (y !== 1 || !x) && log("c")][0];
}
export function d(x, y) {
  return [x, 1, [log("d"), y, log("e")]][0];
}
export function e(x, y) {
  return ["first", (y !== 1 || !x) && [log("f")]][0];
}
export function f(x) {
  return { v: x, w: [class { static { log(this.name); } }] }.v;
}
