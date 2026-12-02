result =
  fallback ||
  // eslint-disable-next-line no-undef
  valid() ? request('success')() : request('error')();
