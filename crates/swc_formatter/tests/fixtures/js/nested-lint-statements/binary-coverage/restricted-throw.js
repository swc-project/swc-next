function fail() {
  /* c8 ignore next */
  throw (
    // Build an error when the caller did not supply one.
    originalError ?? createError()
  );
}
