export async function* stream(items) {
  yield await first();
  for await (const item of items) yield* item;
}
