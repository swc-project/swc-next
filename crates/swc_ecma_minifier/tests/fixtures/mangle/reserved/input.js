export function f(keep, other) {
  var $ = keep + other;
  return function (a) {
    return $ + a + keep;
  };
}
