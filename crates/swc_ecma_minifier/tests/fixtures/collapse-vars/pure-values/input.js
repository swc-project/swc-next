export function array(_, f) {
  var m = [1, 2, 3];
  _.each(m, f);
}
export function fn(run, log) {
  var callback = function named() { return 1; };
  log();
  return run(callback);
}
export function object(f) {
  var options = { a: 1 };
  return f().g(options);
}
export function several(f, g) {
  var a = [1];
  var b = () => 2;
  g();
  return f(b, a);
}
export function refused(f, x) {
  var a = [1];
  var c = x;
  return f(typeof c, a);
}
export function block(f) {
  const options = [];
  {
    const result = {};
    f(options);
    return result;
  }
}
export function blockStrict(f, g) {
  const options = g();
  {
    const result = {};
    f(options);
    return result;
  }
}
