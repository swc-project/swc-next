function fallback() {
  const config = {
    /* c8 ignore next */
    fallback: {
      enabled   : readEnabled(  ),
    },
    active: true,
  };
  return config;
}
