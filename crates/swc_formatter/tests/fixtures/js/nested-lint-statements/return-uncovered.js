function select(config) {
  // eslint-disable-next-line no-undef
  return (
    legacyDefault ||
    config.defaults.forDevelopment ||
    config.defaults.forProduction
  );
}
