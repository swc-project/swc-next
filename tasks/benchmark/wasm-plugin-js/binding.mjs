export async function benchmark(pluginWasm, fixturesJson, warmup, samples, instantiate) {
  if (!(pluginWasm instanceof Uint8Array)) throw new TypeError("pluginWasm must be a Uint8Array");
  if (typeof fixturesJson !== "string") throw new TypeError("fixturesJson must be a string");
  for (const count of [warmup, samples]) {
    if (!Number.isInteger(count) || count < 0 || count > 0xffffffff) {
      throw new TypeError("warmup and samples must be unsigned 32-bit integers");
    }
  }
  const payload = await callPluginHost("__swc_benchmark", bytes => instantiate(bytes, [""]), (call, copy) =>
    call(copy(pluginWasm), copy(textEncoder.encode(fixturesJson)), warmup, samples),
  );
  return decodeString(payload);
}
