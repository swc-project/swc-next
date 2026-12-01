const result = threshold &&
  /* c8 ignore next */
  source.items().map(prepare).filter(accept).find(matches) && alternate;
