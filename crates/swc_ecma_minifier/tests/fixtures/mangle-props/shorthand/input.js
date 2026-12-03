export function f(firstItem, secondItem) {
  const { firstItem: copy } = { firstItem, secondItem };
  return copy;
}
