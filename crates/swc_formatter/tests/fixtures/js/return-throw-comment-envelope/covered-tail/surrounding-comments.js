function* settings() {
  yield (cachedSettings || readCurrentSettings() /* fallback */); /* result */
}
