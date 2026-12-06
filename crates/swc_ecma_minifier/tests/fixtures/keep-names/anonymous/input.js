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
export function pick(fast) {
  let handler, Handler;
  if (fast) handler = () => 1;
  else handler = () => 2;
  if (fast) Handler = class {};
  else Handler = class {};
  return [handler.name, Handler.name];
}
