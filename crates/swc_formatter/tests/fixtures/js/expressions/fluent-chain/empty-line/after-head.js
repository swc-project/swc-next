const selected = client

  .filter(predicate)
  .map(transform)
  .sort(compare);
