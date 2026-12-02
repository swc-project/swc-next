function settings() {
  return (
    cachedSettings ||
    readCurrentSettings() /* c8 ignore next */);
}
