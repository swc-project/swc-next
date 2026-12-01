/* Read from the environment. */
const name=process.env.NAME ??
  getFallback(firstArgument,secondArgument);
