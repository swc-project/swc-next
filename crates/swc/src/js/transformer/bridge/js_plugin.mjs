const jsPluginStack = [];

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
