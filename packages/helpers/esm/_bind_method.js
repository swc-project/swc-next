// A method separated from its base must keep its receiver for a later call
// or tagged template. A missing method can still be short-circuited by ?.().
export function _bind_method(method, receiver) {
  if (method === null || method === void 0) return method;
  return (...args) => Reflect.apply(method, receiver, args);
}
