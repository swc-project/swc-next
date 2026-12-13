const payload = {
  // eslint-disable-next-line no-undef
  names: cache.get(userId).map((item) => item.value).filter(Boolean).join(","),
};
