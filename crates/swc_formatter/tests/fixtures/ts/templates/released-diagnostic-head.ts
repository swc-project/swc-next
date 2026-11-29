const text = tag`raw  twice
  ${(
// @ts-expect-error
build(value.missing, last))}tail ${sibling.another}`;
