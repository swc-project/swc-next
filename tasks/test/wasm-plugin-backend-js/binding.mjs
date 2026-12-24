export async function runTest(name) {
  if (typeof name !== "string") throw new TypeError("name must be a string");
  const payload = await callPluginHost("__swc_run_test", (call, copy) =>
    call(copy(textEncoder.encode(name))),
  );
  if (payload.byteLength !== 0) throw new RangeError("WebAssembly bridge returned an invalid unit result");
}
