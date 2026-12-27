interface Logger {
  log(// Write a message
    // Include optional context
    ...args: string[]
  ): void;
  warn(
    // Include optional context
    ...args: string[]
  ): void;
  info(
    a: A,
    /* b */ b: B,

    c: C,
  ): void;
  debug(
    a: A,
    b: B,

    c: C,
  ): void;
  trace(
    a: A,
    /* b */ b: B,
    c: C,
  ): void;
}
