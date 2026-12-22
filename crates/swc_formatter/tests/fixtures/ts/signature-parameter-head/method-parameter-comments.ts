interface Logger {
  log(// Write a message
    // Include optional context
    ...args: string[]
  ): void;
  warn(
    // Include optional context
    ...args: string[]
  ): void;
}
