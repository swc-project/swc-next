async function read(path) {
  await using file = await open(path);
  return file.read();
}
