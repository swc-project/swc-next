test("passes through", <T>(first: T) => (second: T) => {
  expect(first).toEqual(second);
});

test("checks one signature", <T>(first: T) => {
  expect(first).toBeDefined();
});

it("returns a function", (finish: () => void) => (): void => { finish(); });
