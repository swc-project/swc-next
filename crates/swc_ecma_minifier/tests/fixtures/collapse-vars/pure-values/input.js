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
