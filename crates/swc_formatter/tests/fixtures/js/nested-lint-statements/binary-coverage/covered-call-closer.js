function amount() {
  return rate(current +
    /* c8 ignore next */
    fallback + bias) +
    extra;
}
