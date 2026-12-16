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
export function folded(register) {
  const DEBUG = false;
  const handler = DEBUG ? register : () => {};
  const Service = null ?? class {};
  register(handler, Service);
  return [handler.name, Service.name];
}
export function moved(register) {
  const DEBUG = false;
  const value = DEBUG ? register : () => {};
  const handler = value;
  register(handler);
  return handler.name;
}
export function collapsed(register) {
  const DEBUG = false;
  const handler = DEBUG ? register : () => {};
  return handler.name;
}
export function assigned() {
  let handler;
  handler = function () {};
}
