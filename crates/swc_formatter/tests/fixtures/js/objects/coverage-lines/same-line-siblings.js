function fallback() {
  const config = {
    /* c8 ignore next */
    fallback: readFallback(), allowed: readAllowed(),
    enabled: true,
  };
  return config;
}
