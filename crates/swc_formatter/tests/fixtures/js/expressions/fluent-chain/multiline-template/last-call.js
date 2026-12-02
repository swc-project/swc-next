expect(someFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThr)).toMatchInlineSnapshot(`
  result
`);

expect(someFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThr)).not.toMatchInlineSnapshot(String.raw`
  ${result}
`);

request.fetch(`first
second`).then(`another
message`);

expect(someFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThr)).toMatchInlineSnapshot(`single line`);
