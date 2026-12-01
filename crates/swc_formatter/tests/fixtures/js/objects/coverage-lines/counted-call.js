function fallback() {
  const config = {
    /* c8 ignore next 2 */
    fallback: readFallback(
      defaultValue),
    enabled: readEnabled(  ),
  };
  return config;
}
