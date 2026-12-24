// Included in the bridge runtime only for Wasm hosts that import this backend.
const strictTextDecoder =new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const pluginInstances = [];
const freePluginInstanceIds = [];

// Rust calls on this instance share a linear-memory stack pointer. Synchronous
// calls can nest, but do not interleave two suspended stacks.
let pendingLoad = Promise.resolve();
function callPluginHost(name, invoke) {
  const result = pendingLoad.then(async () => {
    if (typeof WebAssembly.promising !== "function" || typeof WebAssembly.Suspending !== "function") {
      throw new Error("Loading Wasm plugins requires WebAssembly JSPI support");
    }
    const call = WebAssembly.promising(getFunction(name));
    const inputs = [];
    function copy(bytes) {
      const pointer = allocateBytes(bytes);
      inputs.push(pointer);
      return pointer;
    }
    try {
      return takeFallibleResult((await invoke(call, copy)) >>> 0);
    } finally {
      for (const pointer of inputs) initialized().__swc_free(pointer);
    }
  });
  pendingLoad = result.then(() => {}, () => {});
  return result;
}

// A non-JSPI engine can still import and use every synchronous binding.
export const js_runtime_instantiate = typeof WebAssembly.Suspending === "function"
  ? new WebAssembly.Suspending(instantiatePlugin)
  : (_wasm, _len, _options, _optionsLen, result) => {
      writeErrorResult(result, new Error("Loading Wasm plugins requires WebAssembly JSPI support"));
    };

async function instantiatePlugin(wasmPtr, wasmLen, optionsPtr, optionsLen, resultPtr) {
  try {
    const bytes = readMainMemory(wasmPtr, wasmLen);
    const options = parsePluginOptions(readMainString(optionsPtr, optionsLen));
    const instance = await instantiateWasmPlugin(bytes, options);
    const id = reservePluginInstanceId();
    pluginInstances[id] = instance;
    writeResult(resultPtr, 1, id);
  } catch (error) {
    writeErrorResult(resultPtr, error);
  }
}

export function js_runtime_has_export(id, namePtr, nameLen, resultPtr) {
  try {
    const instance = pluginInstanceAt(id);
    const name = readMainString(namePtr, nameLen);
    const exports = instance.exports;
    if (!Object.prototype.hasOwnProperty.call(exports, name) || exports[name] === undefined || exports[name] === null) {
      writeResult(resultPtr, 1, 0);
      return;
    }
    if (typeof exports[name] !== "function") {
      throw new TypeError(`invalid export \`${name}\``);
    }
    writeResult(resultPtr, 1, 1);
  } catch (error) {
    writeErrorResult(resultPtr, error);
  }
}

export function js_runtime_call0(id, namePtr, nameLen, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [], resultPtr);
}

export function js_runtime_call1(id, namePtr, nameLen, a0, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0], resultPtr);
}

export function js_runtime_call2(id, namePtr, nameLen, a0, a1, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1], resultPtr);
}

export function js_runtime_call8(id, namePtr, nameLen, a0, a1, a2, a3, a4, a5, a6, a7, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1, a2, a3, a4, a5, a6, a7], resultPtr);
}

export function js_runtime_read_memory(id, offset, len, destPtr, resultPtr) {
  try {
    const instance = pluginInstanceAt(id);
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
    const instance = pluginInstanceAt(id);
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

export function js_runtime_drop(id) {
  try {
    const instanceId = id >>> 0;
    if (instanceId >= pluginInstances.length || pluginInstances[instanceId] === undefined) return;
    pluginInstances[instanceId] = undefined;
    freePluginInstanceIds.push(instanceId);
  } catch {
    // Dropping must never throw into WebAssembly.
  }
}

export function js_runtime_now_ms() {
  const performance = globalThis.performance;
  return performance !== undefined && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

function reservePluginInstanceId() {
  if (freePluginInstanceIds.length !== 0) {
    const id = freePluginInstanceIds.pop();
    pluginInstances[id] = undefined;
    return id;
  }
  const id = pluginInstances.length;
  pluginInstances.push(undefined);
  return id;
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

function resolvePluginExport(id, namePtr, nameLen) {
  const instance = pluginInstanceAt(id);
  const name = readMainString(namePtr, nameLen);
  const exports = instance.exports;
  if (!Object.prototype.hasOwnProperty.call(exports, name) || exports[name] === undefined || exports[name] === null) {
    throw new ReferenceError(`missing export \`${name}\``);
  }
  const value = exports[name];
  if (typeof value !== "function") {
    throw new TypeError(`invalid export \`${name}\``);
  }
  return value;
}

function callPluginExport(id, namePtr, nameLen, args, resultPtr) {
  try {
    const func = resolvePluginExport(id, namePtr, nameLen);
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

function parsePluginOptions(source) {
  const options = JSON.parse(source);
  if (!Array.isArray(options) || options.some((option) => typeof option !== "string")) {
    throw new TypeError("invalid plugin options");
  }
  return options;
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
