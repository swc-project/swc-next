async function run() {
  // @ts-expect-error
  (
    await missingSource.load(request)
  ).finish();
}
