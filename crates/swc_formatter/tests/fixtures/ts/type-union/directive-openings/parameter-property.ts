class Component {
  constructor(
    // @ts-expect-error unresolved props
    public value:
      A | B | C = defaults,
  ) {}
}
