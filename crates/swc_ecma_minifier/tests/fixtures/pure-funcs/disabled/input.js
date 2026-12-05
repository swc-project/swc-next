import invariant from "invariant";
export function f(a, b) {
  invariant(a, "message");
  invariant(a(), b);
  Math.floor(a);
  Math["floor"](b());
  return a ? Math.floor(1) : b;
}
