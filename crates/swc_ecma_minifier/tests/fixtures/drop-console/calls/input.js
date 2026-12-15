export function f(a) {
  function g() {
    return a;
  }
  console.log(g());
  console.log.call(console, a);
  var b = console.error(a);
  console?.warn(a);
  console.info?.(a);
  console?.trace(a)?.value.length;
  return [b, a];
}
console.log(f(1));
export const h = function render() { console.log(render); };
