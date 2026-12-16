export function write(m) {
  const e = g(m);
  x = 1;
  h(e);
}
export function call(m) {
  const e = g(m);
  k();
  h(e);
}
export function assigned(m) {
  const e = (y = g(m));
  h(y, e);
}
export function read(m) {
  const e = g(m);
  h(z, e);
}
export function readWritten(m) {
  const e = g(m);
  h(x, e);
}
