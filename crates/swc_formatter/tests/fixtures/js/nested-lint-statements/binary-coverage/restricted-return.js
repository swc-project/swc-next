function amount() {
  /* c8 ignore next */
  return (
    // Use the old rate if the current one is absent.
    currentRate ?? defaultRate()
  );
}
