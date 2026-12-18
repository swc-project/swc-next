// eslint-disable-next-line no-undef
const ok = flag &&
  isAuthenticationEnabled(user.role, options) &&
  hasAccessToSelectedResource(user) &&
  hasPermissionToEditSettings(user);
