function local(await) {
  const read = (value = await) => value;
  return async () => read();
}
function globalRead() {
  const read = (value = await) => value;
  return async () => read();
}
