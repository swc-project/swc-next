register(
  defaults,
  (request) =>
    // eslint-disable-next-line comma-dangle
    request.getApplicationContext().getCurrentConfiguration().getEffectiveAccountSettings()
);

test("reads settings", () => -
  // eslint-disable-next-line comma-dangle
  readSettings()
);
