// Included in the bridge runtime only for Wasm hosts that import this backend.
const strictTextDecoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const pluginInstances = [];
const freePluginInstanceIds = [];

function decodeLinkedModule(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let offset = 0;
  function field() {
    const length = view.getUint32(offset, true);
    offset += 4;
    if (length > bytes.length - offset) throw new RangeError("invalid linked Wasm module");
    const value = bytes.subarray(offset, offset + length);
    offset += length;
    return value;
  }
  const wasm = field();
  const names = [];
  while (offset < bytes.length) names.push(strictTextDecoder.decode(field()));
  return [wasm, names];
}

function pluginFunction(instance, name) {
  if (!Object.hasOwn(instance.exports, name)) throw new ReferenceError("missing Wasm export: " + name);
  const value = instance.exports[name];
  if (typeof value !== "function") throw new TypeError("invalid Wasm function export: " + name);
  return value;
}

// Offer this entry to one JsInstance parameter of a synchronous Rust call.
function withPluginInstance(instance, names, run) {
  const entry = { instance, functions: names.map(name => pluginFunction(instance, name)), taken: false };
  const id = freePluginInstanceIds.pop() ?? pluginInstances.length;
  pluginInstances[id] = entry;
  try {
    return run(id);
  } finally {
    // Rust may already have dropped the entry and reused its slot during run().
    if (!entry.taken) js_runtime_drop_instance(id);
  }
}

export function js_runtime_take_instance(id) {
  const entry = pluginInstances[id >>> 0];
  if (!entry || entry.taken) return -1n;
  entry.taken = true;
  return BigInt(entry.functions.length);
}

export function js_runtime_drop_instance(id) {
  const slot = id >>> 0;
  pluginInstances[slot] = undefined;
  freePluginInstanceIds.push(slot);
}

export function js_runtime_resolve_function(id, namePtr, nameLen, resultPtr) {
  try {
    const { instance, functions } = pluginInstanceAt(id);
    const name = readMainString(namePtr, nameLen);
    writeResult(resultPtr, 1, functions.push(pluginFunction(instance, name)) - 1);
  } catch (error) {
    writeErrorResult(resultPtr, error);
  }
}

export function js_runtime_call0(id, index, resultPtr) {
  callPluginExport(id, index, [], resultPtr);
}

export function js_runtime_call1(id, index, a0, resultPtr) {
  callPluginExport(id, index, [a0], resultPtr);
}

export function js_runtime_call2(id, index, a0, a1, resultPtr) {
  callPluginExport(id, index, [a0, a1], resultPtr);
}

export function js_runtime_call8(id, index, a0, a1, a2, a3, a4, a5, a6, a7, resultPtr) {
  callPluginExport(id, index, [a0, a1, a2, a3, a4, a5, a6, a7], resultPtr);
}

export function js_runtime_read_memory(id, offset, len, destPtr, resultPtr) {
  try {
    const { instance } = pluginInstanceAt(id);
    const memory = pluginMemory(instance);
    const sourceOffset = offset >>> 0;
    const length = len >>> 0;
    const pluginBuffer = memory.buffer;
    if (sourceOffset > pluginBuffer.byteLength || length > pluginBuffer.byteLength - sourceOffset) {
      throw new RangeError("memory read out of bounds");
    }
    if (length !== 0) {
      const destination = destPtr >>> 0;
      const mainBuffer = initialized().memory.buffer;
      if (destination > mainBuffer.byteLength || length > mainBuffer.byteLength - destination) {
        throw new RangeError("memory read out of bounds");
      }
      new Uint8Array(mainBuffer, destination, length).set(
        new Uint8Array(pluginBuffer, sourceOffset, length),
      );
    }
    writeResult(resultPtr, 0);
  } catch (error) {
    writeErrorResult(resultPtr, error);
  }
}

export function js_runtime_write_memory(id, offset, len, srcPtr, resultPtr) {
  try {
    const { instance } = pluginInstanceAt(id);
    const memory = pluginMemory(instance);
    const targetOffset = offset >>> 0;
    const length = len >>> 0;
    const pluginBuffer = memory.buffer;
    if (targetOffset > pluginBuffer.byteLength || length > pluginBuffer.byteLength - targetOffset) {
      throw new RangeError("memory write out of bounds");
    }
    if (length !== 0) {
      const source = srcPtr >>> 0;
      const mainBuffer = initialized().memory.buffer;
      if (source > mainBuffer.byteLength || length > mainBuffer.byteLength - source) {
        throw new RangeError("memory write out of bounds");
      }
      new Uint8Array(pluginBuffer, targetOffset, length).set(
        new Uint8Array(mainBuffer, source, length),
      );
    }
    writeResult(resultPtr, 0);
  } catch (error) {
    writeErrorResult(resultPtr, error);
  }
}

export function js_runtime_now_ms() {
  const performance = globalThis.performance;
  return performance !== undefined && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

function pluginInstanceAt(id) {
  const instanceId = id >>> 0;
  const instance = pluginInstances[instanceId];
  if (instance === undefined) {
    throw new RangeError(`unknown WebAssembly plugin instance: ${instanceId}`);
  }
  return instance;
}

function pluginMemory(instance) {
  const memory = instance.exports.memory;
  if (!(memory instanceof WebAssembly.Memory)) {
    throw new TypeError("Missing WebAssembly export: memory");
  }
  return memory;
}

function callPluginExport(id, index, args, resultPtr) {
  try {
    const { functions } = pluginInstanceAt(id);
    const slot = index >>> 0;
    if (slot >= functions.length) throw new RangeError("unknown Wasm function index: " + slot);
    const func = functions[slot];
    writeCallResult(resultPtr, func(...args));
  } catch (error) {
    writeErrorResult(resultPtr, error);
  }
}

function writeCallResult(resultPtr, value) {
  if (value === undefined) {
    writeResult(resultPtr, 0);
    return;
  }
  if (typeof value === "bigint") {
    const bits = BigInt.asUintN(64, value);
    writeResult(resultPtr, 2, Number(bits & 0xffffffffn), Number(bits >> 32n));
    return;
  }
  if (typeof value === "number") {
    if (!Number.isInteger(value) || value < -0x80000000 || value > 0x7fffffff) {
      throw new TypeError("unsupported Wasm ABI i32 result");
    }
    writeResult(resultPtr, 1, value >>> 0);
    return;
  }
  throw new TypeError("unsupported Wasm ABI result value");
}

function readMainMemory(pointer, length) {
  const memory = initialized().memory.buffer;
  const offset = pointer >>> 0;
  const size = length >>> 0;
  if (offset > memory.byteLength || size > memory.byteLength - offset) {
    throw new RangeError("WebAssembly memory access is out of bounds");
  }
  return new Uint8Array(memory, offset, size).slice();
}

function readMainString(pointer, length) {
  return strictTextDecoder.decode(readMainMemory(pointer, length));
}

function writeResult(resultPtr, tag, lo = 0, hi = 0) {
  try {
    const memory = initialized().memory.buffer;
    const pointer = resultPtr >>> 0;
    if (pointer > memory.byteLength - 16) return;
    const view = new DataView(memory, pointer, 16);
    view.setUint32(0, tag >>> 0, true);
    view.setUint32(4, lo >>> 0, true);
    view.setUint32(8, hi >>> 0, true);
    view.setUint32(12, 0, true);
  } catch {
    // Leave the slot untouched so Rust reports an invalid runtime result.
  }
}

function writeErrorResult(resultPtr, error) {
  let pointer = 0;
  let length = 0;
  try {
    const bytes = textEncoder.encode(errorMessage(error));
    const api = initialized();
    const allocated = api.__swc_alloc(bytes.byteLength) >>> 0;
    if (allocated !== 0) {
      new Uint8Array(api.memory.buffer, allocated + 4, bytes.byteLength).set(bytes);
      pointer = allocated;
      length = bytes.byteLength;
    }
  } catch {
    pointer = 0;
    length = 0;
  }
  writeResult(resultPtr, 3, pointer, length);
}

function errorMessage(error) {
  if (error instanceof Error) {
    return error.message || String(error);
  }
  if (error !== null && typeof error === "object" && typeof error.message === "string") {
    return error.message || "unknown JavaScript error";
  }
  const text = String(error);
  return text || "unknown JavaScript error";
}
