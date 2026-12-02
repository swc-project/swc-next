const value = enabled ? () => {
  missing(); } : fallback; // eslint-disable-line no-undef

const ready = invoke(() => {
  missing(); }) && available; // eslint-disable-line no-undef
