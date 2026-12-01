function f(
  // @ts-expect-error unresolved props
  value:
    A | B | C = defaults,
) {}
