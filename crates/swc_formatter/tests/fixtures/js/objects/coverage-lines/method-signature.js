function fallback() {
  const config = {
    /* c8 ignore next 3 */
    buildFallback(first, second, third) {
      return   read(  first  );
    }, fallback: readFallback(),
    enabled: true,
  };
  return config;
}
