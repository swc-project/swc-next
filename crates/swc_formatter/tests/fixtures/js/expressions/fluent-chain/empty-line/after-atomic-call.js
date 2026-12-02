const selected = makeClient()

  .filter(predicate)
  .map(transform)
  .sort(compare);
