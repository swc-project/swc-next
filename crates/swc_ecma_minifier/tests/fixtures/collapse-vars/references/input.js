export function sequenceCallee(f) {
  var o = f();
  return (0, o.m)();
}
export function optionalCallee(f) {
  var o = f();
  return (0, o.m)?.();
}
export function assignedCallee(f) {
  var o;
  o = f();
  return (0, o.m)();
}
export function sequenceTag(f) {
  var o = f();
  return (0, o.m)``;
}
