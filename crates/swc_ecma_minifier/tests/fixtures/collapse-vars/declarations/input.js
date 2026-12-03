export function first(f) {
  var a = f();
  return a.b;
}
export function test(f, g) {
  let a = f();
  if (a) g();
}
export function member(o, name) {
  var events = o.events[name] || (o.events[name] = []);
  return events.push(name);
}
export function computed(o, c, value) {
  var self = o;
  var method = c.reset ? "reset" : "set";
  self[method](value);
}
export function shorthand(f) {
  const value = f();
  return { value };
}
export function unused() {
  var value = { a: 1 };
  var alias = value;
}
