async function run() {
  // @ts-expect-error
  (await missingSource.load(request)).select({ first: firstValue, second: secondValue }).finish();
}
