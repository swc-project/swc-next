// @ts-expect-error
const field:
  First | (
    Second
    // Use the fallback type here.
  ) = value;
