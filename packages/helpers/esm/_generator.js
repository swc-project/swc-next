// A generator's parameter initializers run before its iterator is returned.
// Keep the public function's prototype even when each call closes over a new body.
export function _generator(fn) {
  const model = function* () {};
  Object.setPrototypeOf(fn, Object.getPrototypeOf(model));
  fn.prototype = model.prototype;
  return (body, receiver, args) => {
    body.prototype = fn.prototype;
    return Reflect.apply(body, receiver, args);
  };
}
