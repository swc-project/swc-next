export function f(a) {
  if (DEBUG) a("debug");
  var level = LEVEL;
  return [level + 1, { DEBUG }, NAME + "!", EMPTY, undefined];
}
