expect(() =>
  // @ts-expect-error
  new MissingConstructor(),
).toThrow();
