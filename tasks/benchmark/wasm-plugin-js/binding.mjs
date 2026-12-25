export async function benchmark(pluginWasm, fixturesJson, warmup, samples, instantiate) {
  if (!(pluginWasm instanceof Uint8Array)) throw new TypeError("pluginWasm must be a Uint8Array");
  if (typeof fixturesJson !== "string") throw new TypeError("fixturesJson must be a string");
  for (const count of [warmup, samples]) {
    if (!Number.isInteger(count) || count < 0 || count > 0xffffffff) {
      throw new TypeError("warmup and samples must be unsigned 32-bit integers");
    }
  }
  const abi = initialized();
  const start = js_runtime_now_ms();
  const [wasm, names] = withEncodedBytes(pluginWasm, ptr =>
    decodeLinkedModule(takeFallibleResult(abi.__swc_relink_plugin(ptr) >>> 0)),
  );
  const instance = await instantiate(wasm, [""]);
  return withPluginInstance(instance, names, id => {
    const loadMs = js_runtime_now_ms() - start;
    return withEncodedString(fixturesJson, ptr =>
      decodeString(takeFallibleResult(abi.__swc_benchmark(id, loadMs, ptr, warmup, samples) >>> 0)),
    );
  });
}
