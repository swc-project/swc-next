function loadFallback(config) {
  /* c8 ignore next */
  if (!config) { throw new Error("Missing config"); }
  return config.value;
}
