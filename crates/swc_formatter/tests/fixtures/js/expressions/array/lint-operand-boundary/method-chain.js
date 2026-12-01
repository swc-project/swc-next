const failures = [
  !(
    // eslint-disable-next-line no-undef
    items.filter((x) => x.enabled).map((x) => x.id).includes(missing)),
];
