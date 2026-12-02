const settings = (
  // eslint-disable-next-line no-undef
  NATIVE_BUILD
) // set by the bundler
  ? loadNativeConfiguration()
  : loadBrowserConfiguration();
