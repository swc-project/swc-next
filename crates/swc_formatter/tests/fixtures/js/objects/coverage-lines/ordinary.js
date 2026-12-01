function fallback() {
  const config = {
    /* Default value */
    fallback: readFallback(),
    enabled: true,
  };
  return config;
}
