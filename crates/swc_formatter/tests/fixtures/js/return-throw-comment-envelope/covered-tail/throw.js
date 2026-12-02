function throwDownloadError() {
  throw (
    cachedErrorFromPreviousDownloadAttempt ||
    makeErrorForCurrentDownloadAttempt() /* c8 ignore next */
  );
}
