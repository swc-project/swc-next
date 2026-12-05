import invariant from "invariant";
export function f(a) {
  function local() {}
  local(a());
  Math?.floor(a());
  invariant?.(a());
  invariant(...a);
  var b = invariant(a);
  return [b, Math.floor(a)];
}
