function settings() {
  const current = (
    cachedSettings ||
    readCurrentSettings() /* c8 ignore next */);
}
