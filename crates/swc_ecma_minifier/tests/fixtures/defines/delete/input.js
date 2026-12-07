export function f(a) {
  delete a[KEY];
  delete a[process.env.NODE_ENV];
}
