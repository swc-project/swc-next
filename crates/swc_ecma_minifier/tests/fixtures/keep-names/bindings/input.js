export function f(first = () => {}) {
  const arrow = () => {};
  let expression = function () {};
  let assigned;
  assigned = class {};
  const named = function inner() {};
  const value = 1;
  return [first.name, arrow.name, expression.name, assigned.name, named.name, value];
}
