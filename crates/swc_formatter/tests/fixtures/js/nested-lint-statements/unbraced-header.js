try {
  work();
} catch (error) { if (enabled) // eslint-disable-line no-undef
  report(error);
}
