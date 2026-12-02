// eslint-disable-next-line no-undef
enabled = api.isEnabled(firstOption, secondOption) && (
  config.active || legacyFallback);

// eslint-disable-next-line no-undef
const result = condition && (
  // Why the fallback exists
  value || fallback
);

// eslint-disable-next-line no-undef
const allowed = enabled && ( /* fallback */
  config.active || legacyFallback);
