expect(() =>
  // @ts-expect-error
  missingCallback(),
).toThrow();
