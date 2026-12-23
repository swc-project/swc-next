// Runtime support for generated SWC Next WebAssembly bindings.
const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8", { ignoreBOM: true });
const strictTextDecoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const jsPluginStack = [];
const pluginInstances = [];
const freePluginInstanceIds = [];
let wasm;
let initialization;

export function invoke_js_plugin(passIndex, astPtr, astLen, semPtr, semLen) {
  const frame = jsPluginStack[jsPluginStack.length - 1];
  if (frame === undefined) return 0;
  const api = initialized();
  const astBytes = new Uint8Array(api.memory.buffer, astPtr >>> 0, astLen >>> 0).slice();
  const semLength = semLen >>> 0;
  const semBytes =
    semLength === 0
      ? undefined
      : new Uint8Array(api.memory.buffer, semPtr >>> 0, semLength).slice();
  let edited;
  try {
    edited = frame.callback(passIndex >>> 0, astBytes, semBytes);
  } catch (error) {
    frame.thrown = true;
    frame.error = error;
    return 0;
  }
  if (!(edited instanceof Uint8Array)) {
    frame.thrown = true;
    frame.error = new TypeError("pluginCallback must return a Uint8Array");
    return 0;
  }
  const pointer = api.__swc_alloc(edited.byteLength) >>> 0;
  if (pointer === 0) {
    frame.thrown = true;
    frame.error = new RangeError("WebAssembly allocation failed");
    return 0;
  }
  new Uint8Array(api.memory.buffer, pointer + 4, edited.byteLength).set(edited);
  return pointer;
}

export function withJsPluginCallback(callback, run) {
  if (callback === undefined) return run();
  if (typeof callback !== "function") {
    throw new TypeError("pluginCallback must be a function");
  }
  const frame = { callback, thrown: false, error: undefined };
  jsPluginStack.push(frame);
  try {
    const result = run();
    if (frame.thrown) throw frame.error;
    return result;
  } catch (error) {
    if (frame.thrown) throw frame.error;
    throw error;
  } finally {
    jsPluginStack.pop();
  }
}

export function initializeSync(input, imports = {}) {
  if (wasm !== undefined) return wasm;
  if (initialization !== undefined) {
    throw new Error("WebAssembly bridge initialization is already in progress");
  }
  if (!isBufferSource(input) && !(input instanceof WebAssembly.Module)) {
    return finalize(input);
  }
  const module = input instanceof WebAssembly.Module ? input : new WebAssembly.Module(input);
  return finalize(new WebAssembly.Instance(module, imports));
}

export function initializeAsync(initialize) {
  if (wasm !== undefined) return Promise.resolve(wasm);
  if (initialization !== undefined) return initialization;
  initialization = Promise.resolve()
    .then(initialize)
    .then(finalize)
    .catch((error) => {
      initialization = undefined;
      throw error;
    });
  return initialization;
}

function finalize(instance) {
  const exports = instance instanceof WebAssembly.Instance ? instance.exports : instance;
  if (exports === null || typeof exports !== "object") {
    throw new TypeError("WebAssembly exports must be an object");
  }
  for (const name of ["memory", "__swc_alloc", "__swc_free"]) {
    if (!(name in exports)) throw new WebAssembly.LinkError(`Missing WebAssembly export: ${name}`);
  }
  wasm = exports;
  initialization = undefined;
  return wasm;
}

export function getFunction(name) {
  const value = initialized()[name];
  if (typeof value !== "function") {
    throw new WebAssembly.LinkError(`Missing WebAssembly export: ${name}`);
  }
  return value;
}

export function withEncodedString(value, callback) {
  return withEncodedBytes(textEncoder.encode(value), callback);
}

export function withEncodedBytes(value, callback) {
  const api = initialized();
  const pointer = api.__swc_alloc(value.length) >>> 0;
  if (pointer === 0) throw new RangeError("WebAssembly allocation failed");
  try {
    new Uint8Array(api.memory.buffer, pointer + 4, value.length).set(value);
    return callback(pointer);
  } finally {
    api.__swc_free(pointer);
  }
}

export function takeBytes(pointer) {
  const api = initialized();
  if (pointer === 0) throw new RangeError("WebAssembly bridge returned a null result");
  try {
    const memory = api.memory.buffer;
    if (pointer > memory.byteLength - 4) {
      throw new RangeError("WebAssembly bridge returned an invalid buffer");
    }
    const length = new DataView(memory).getUint32(pointer, true);
    if (length > memory.byteLength - pointer - 4) {
      throw new RangeError("WebAssembly bridge returned an invalid buffer");
    }
    return new Uint8Array(memory, pointer + 4, length).slice();
  } finally {
    api.__swc_free(pointer);
  }
}

export function takeString(pointer) {
  return decodeString(takeBytes(pointer));
}

export function takeFallibleResult(pointer) {
  const result = takeBytes(pointer);
  if (result.byteLength < 4) {
    throw new RangeError("WebAssembly bridge returned an invalid fallible result");
  }
  const status = new DataView(result.buffer, result.byteOffset, result.byteLength).getUint32(0, true);
  const payload = result.slice(4);
  if (status === 0) return payload;
  if (status === 1) throw new Error(decodeString(payload));
  throw new RangeError("WebAssembly bridge returned an unknown result status");
}

export function decodeString(value) {
  return textDecoder.decode(value);
}

export function decodeU32(value) {
  return dataView(value, 4, "u32").getUint32(0, true);
}

export function decodeI32(value) {
  return dataView(value, 4, "i32").getInt32(0, true);
}

export function decodeF64(value) {
  return dataView(value, 8, "f64").getFloat64(0, true);
}

export function decodeBoolean(value) {
  if (value === 0) return false;
  if (value === 1) return true;
  throw new RangeError("WebAssembly bridge returned an invalid boolean");
}

function dataView(value, length, type) {
  if (value.byteLength !== length) {
    throw new RangeError(`WebAssembly bridge returned an invalid ${type}`);
  }
  return new DataView(value.buffer, value.byteOffset, value.byteLength);
}

function initialized() {
  if (wasm === undefined) throw new Error("WebAssembly bridge is not initialized");
  return wasm;
}

function isBufferSource(value) {
  return value instanceof ArrayBuffer || ArrayBuffer.isView(value);
}

export function js_runtime_instantiate(wasmPtr, wasmLen, importsPtr, importsLen, resultPtr) {
  try {
    const wasmBytes = readMainMemory(wasmPtr, wasmLen);
    const descriptorBytes = readMainMemory(importsPtr, importsLen);
    const imports = parseImportDescriptors(descriptorBytes);
    const instanceId = reservePluginInstanceId();
    try {
      const importObject = Object.create(null);
      for (let index = 0; index < imports.length; index++) {
        const descriptor = imports[index];
        let moduleObject = importObject[descriptor.module];
        if (moduleObject === undefined) {
          moduleObject = Object.create(null);
          importObject[descriptor.module] = moduleObject;
        }
        moduleObject[descriptor.name] = createHostImportWrapper(instanceId, index, descriptor);
      }
      const module = new WebAssembly.Module(wasmBytes);
      const instance = new WebAssembly.Instance(module, importObject);
      if (!(instance.exports.memory instanceof WebAssembly.Memory)) {
        throw new WebAssembly.LinkError("Missing WebAssembly export: memory");
      }
      pluginInstances[instanceId] = instance;
      writeResult(resultPtr, 1, instanceId);
    } catch (error) {
      pluginInstances[instanceId] = undefined;
      freePluginInstanceIds.push(instanceId);
      throw error;
    }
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

export function js_runtime_call3(id, namePtr, nameLen, a0, a1, a2, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1, a2], resultPtr);
}

export function js_runtime_call4(id, namePtr, nameLen, a0, a1, a2, a3, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1, a2, a3], resultPtr);
}

export function js_runtime_call5(id, namePtr, nameLen, a0, a1, a2, a3, a4, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1, a2, a3, a4], resultPtr);
}

export function js_runtime_call6(id, namePtr, nameLen, a0, a1, a2, a3, a4, a5, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1, a2, a3, a4, a5], resultPtr);
}

export function js_runtime_call7(id, namePtr, nameLen, a0, a1, a2, a3, a4, a5, a6, resultPtr) {
  callPluginExport(id, namePtr, nameLen, [a0, a1, a2, a3, a4, a5, a6], resultPtr);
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

export const jsRuntimeImports = Object.freeze(
  Object.assign(Object.create(null), {
    js_runtime_instantiate,
    js_runtime_has_export,
    js_runtime_call0,
    js_runtime_call1,
    js_runtime_call2,
    js_runtime_call3,
    js_runtime_call4,
    js_runtime_call5,
    js_runtime_call6,
    js_runtime_call7,
    js_runtime_call8,
    js_runtime_read_memory,
    js_runtime_write_memory,
    js_runtime_drop,
    js_runtime_now_ms,
  }),
);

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

function createHostImportWrapper(instanceId, importId, descriptor) {
  const { params, results } = descriptor;
  return (...args) => {
    if (args.length !== params.length) {
      throw new TypeError("host function argument count mismatch");
    }
    let size = 0;
    for (const param of params) size += param === 0 ? 4 : 8;
    const encoded = new Uint8Array(size);
    const view = new DataView(encoded.buffer);
    let offset = 0;
    for (let index = 0; index < params.length; index++) {
      const param = params[index];
      const value = args[index];
      if (param === 0) {
        if (
          typeof value !== "number" ||
          !Number.isInteger(value) ||
          value < -0x80000000 ||
          value > 0x7fffffff
        ) {
          throw new TypeError("invalid i32 host function argument");
        }
        view.setInt32(offset, value, true);
        offset += 4;
      } else {
        if (
          typeof value !== "bigint" ||
          value < -(1n << 63n) ||
          value >= 1n << 63n
        ) {
          throw new TypeError("invalid i64 host function argument");
        }
        view.setBigInt64(offset, value, true);
        offset += 8;
      }
    }
    const api = initialized();
    const dispatch = api.__swc_plugin_js_host_call;
    if (typeof dispatch !== "function") {
      throw new Error("WebAssembly bridge does not export __swc_plugin_js_host_call");
    }
    const resultPointer = withEncodedBytes(encoded, (argsPointer) =>
      dispatch(instanceId, importId, argsPointer) >>> 0,
    );
    const payload = takeFallibleResult(resultPointer);
    return decodeHostResult(payload, results);
  };
}

function decodeHostResult(payload, results) {
  if (results.length === 0) {
    if (payload.byteLength !== 0) {
      throw new RangeError("host function returned an invalid void result");
    }
    return undefined;
  }
  const view = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
  if (results[0] === 0) {
    if (payload.byteLength !== 4) {
      throw new RangeError("host function returned an invalid i32 result");
    }
    return view.getInt32(0, true);
  }
  if (payload.byteLength !== 8) {
    throw new RangeError("host function returned an invalid i64 result");
  }
  return view.getBigInt64(0, true);
}

function parseImportDescriptors(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let offset = 0;
  const u32 = () => {
    if (offset > bytes.byteLength - 4) {
      throw new RangeError("invalid host import descriptor");
    }
    const value = view.getUint32(offset, true);
    offset += 4;
    return value;
  };
  const utf8 = (length) => {
    if (length > bytes.byteLength - offset) {
      throw new RangeError("invalid host import descriptor");
    }
    const value = strictTextDecoder.decode(bytes.subarray(offset, offset + length));
    offset += length;
    return value;
  };
  const types = (count) => {
    if (count > bytes.byteLength - offset) {
      throw new RangeError("invalid host import descriptor");
    }
    const result = new Uint8Array(count);
    for (let index = 0; index < count; index++) {
      const value = bytes[offset++];
      if (value !== 0 && value !== 1) {
        throw new RangeError("invalid host import descriptor type");
      }
      result[index] = value;
    }
    return result;
  };
  const count = u32();
  const descriptors = [];
  for (let index = 0; index < count; index++) {
    const module = utf8(u32());
    const name = utf8(u32());
    const params = types(u32());
    const resultCount = u32();
    if (resultCount > 1) {
      throw new RangeError("host functions support at most one result");
    }
    const results = types(resultCount);
    descriptors.push({ module, name, params, results });
  }
  if (offset !== bytes.byteLength) {
    throw new RangeError("invalid host import descriptor");
  }
  return descriptors;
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
