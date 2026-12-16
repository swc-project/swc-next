export function report(message) {
  const error = createError(message);
  console.error(error);
}
function logError() {
  const error = new Error("ssr-error-log");
  console.error(error);
}
export default function Page() {
  logError();
  return null;
}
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
export function objectWrite(m) {
  const e = g(m);
  h(mode, e);
}
globalThis.mode = 1;
export function accessor(f) {
  const o = f();
  return console._stdout === o;
}
export function listen(f) {
  if (typeof window !== "undefined") window.addEventListener("load", f);
}
