// Each shared JS handle owns one strong reference to the initialized Rust instance.
const instancePointers = new WeakMap();
const instanceFinalizer = new FinalizationRegistry(pointer => initialized().__swc_drop_wasm_plugins(pointer));

export function relinkWasmPlugins(sources) {
  if (!(sources instanceof Uint8Array)) throw new TypeError("sources must be a Uint8Array");
  const abi = initialized();
  return withEncodedBytes(sources, ptr =>
    decodeLinkedModule(takeFallibleResult(abi.__swc_relink_wasm_plugins(ptr) >>> 0)),
  );
}

export function bindWasmPlugins(instance, names) {
  const abi = initialized();
  const pointer = withPluginInstance(instance, names, id =>
    decodeU32(takeFallibleResult(abi.__swc_bind_wasm_plugins(id) >>> 0)),
  );
  try {
    const handle = Object.freeze(Object.create(null));
    instancePointers.set(handle, pointer);
    instanceFinalizer.register(handle, pointer);
    return handle;
  } catch (error) {
    abi.__swc_drop_wasm_plugins(pointer);
    throw error;
  }
}

const emptyPluginBuffer = new Uint8Array(0);

// Only this binding can turn handles into pointers. The caller's pass plan
// contains array indices, never linear-memory addresses.
function encodeInstanceTable(instances) {
  if (instances === undefined) return emptyPluginBuffer;
  if (!Array.isArray(instances)) throw new TypeError("wasmInstances must be an array");
  const count = instances.length;
  const bytes = new Uint8Array(count * 4);
  const view = new DataView(bytes.buffer);
  for (let i = 0; i < count; i++) {
    const pointer = instancePointers.get(instances[i]);
    if (pointer === undefined) throw new TypeError("unknown Wasm plugin instance");
    view.setUint32(i * 4, pointer, true);
  }
  return bytes;
}

export function transformSync(source, sourceUtf16Len, options, pluginPlan = emptyPluginBuffer, pluginCallback, wasmInstances) {
  if (!(source instanceof Uint8Array)) throw new TypeError("source must be a Uint8Array");
  if (!Number.isInteger(sourceUtf16Len) || sourceUtf16Len < 0 || sourceUtf16Len > 0xffffffff) {
    throw new TypeError("sourceUtf16Len must be an unsigned 32-bit integer");
  }
  if (!(options instanceof Uint8Array)) throw new TypeError("options must be a Uint8Array");
  if (!(pluginPlan instanceof Uint8Array)) throw new TypeError("pluginPlan must be a Uint8Array");
  const table = encodeInstanceTable(wasmInstances);
  const abi = initialized();
  return withJsPluginCallback(pluginCallback, () =>
    withEncodedBytes(source, src =>
      withEncodedBytes(options, opts =>
        withEncodedBytes(pluginPlan, plan => {
          const run = tablePtr => takeFallibleResult(abi.__swc_transform_sync(src, sourceUtf16Len, opts, plan, tablePtr) >>> 0);
          // With no plugins, both inputs are the same private empty buffer.
          return table === pluginPlan ? run(plan) : withEncodedBytes(table, run);
        }),
      ),
    ),
  );
}
