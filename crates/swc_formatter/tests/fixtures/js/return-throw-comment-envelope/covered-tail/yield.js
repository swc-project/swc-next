function* results() {
  yield ((
    cachedResult ||
    getLatestResult() /* c8 ignore next */
  ));
}
