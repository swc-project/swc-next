export function a(register) {
  const arrow = () => {};
  return register(arrow);
}
export function b(register) {
  var expression = function () {};
  return register(expression);
}
export function c(register) {
  const Class = class {};
  return register(Class);
}
