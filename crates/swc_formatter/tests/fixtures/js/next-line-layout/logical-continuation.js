function check() {
  // eslint-disable-next-line no-undef
  return featureFlag &&
    isAuthenticationEnabled &&
    hasAccessToSelectedResource &&
    hasPermissionToEditSettings;
}
