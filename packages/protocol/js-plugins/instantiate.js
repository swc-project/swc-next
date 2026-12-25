// Shared by Node-API and the bridge_cli Wasm import. The relinker defers
// guest constructors until after we have published the instance to the import.
export async function instantiateWasmPlugin(bytes, options) {
  let instance;
  const encoder = new TextEncoder();
  const env = Object.create(null);
  env.swc_plugin_get_options = index => {
    const option = options[index >>> 0];
    if (option === undefined) throw new RangeError("unknown Wasm plugin index " + (index >>> 0));
    if (!instance) throw new Error("plugin instance is not initialized");
    const bytes = encoder.encode(option);
    if (bytes.length > 0x7fffffff) throw new RangeError("Wasm plugin options exceed ABI limits");
    const pointer = instance.exports.swc_provider_heap_alloc(Math.max(1, bytes.length), 1) >>> 0;
    if (!pointer) throw new RangeError("invalid plugin options allocation");
    // Allocation may grow memory. Fetch the current buffer before copying.
    new Uint8Array(instance.exports.memory.buffer, pointer, bytes.length).set(bytes);
    return BigInt(pointer) | (BigInt(bytes.length) << 32n);
  };
  ({ instance } = await WebAssembly.instantiate(bytes, { __proto__: null, env }));
  if (!(instance.exports.memory instanceof WebAssembly.Memory)) {
    throw new WebAssembly.LinkError("Missing WebAssembly export: memory");
  }
  return instance;
}
