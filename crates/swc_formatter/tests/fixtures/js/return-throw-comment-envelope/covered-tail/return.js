function readSettings() {
  return (
    cachedSettingsFromPreviousServerResponse ||
    readSettingsFromCurrentServerResponse() /* c8 ignore next */
  );
}
