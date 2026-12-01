function* entries() {
  /* c8 ignore next */
  yield (
    // The cached entry may be absent.
    cachedEntry ?? readEntry()
  );
}
