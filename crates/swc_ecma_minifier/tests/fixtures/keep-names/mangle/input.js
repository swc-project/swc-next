export function f() {
  function inner() {}
  const g = function named() {
    return named;
  };
  class Local {}
  return [inner, g, Local];
}
