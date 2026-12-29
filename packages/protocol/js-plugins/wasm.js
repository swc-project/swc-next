import { instantiateWasmPlugin } from "./instantiate.js";

const typedArrayName = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag).get;
const bufferByteLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, "byteLength").get;

function sourceBytes(source) {
  // These getters check internal slots across realms. TypedArray#set can use
  // the original view directly, including its byte offset and length.
  if (typedArrayName.call(source) === "Uint8Array") return source;
  try {
    bufferByteLength.call(source);
  } catch {
    throw new TypeError("Wasm plugin source must be a Uint8Array or ArrayBuffer");
  }
  return new Uint8Array(source);
}

// One loader per binding: instance handles from different bindings are not interchangeable.
export function createWasmPluginLoader(binding) {
  const key = {};
  let readWasmPlugin;
  class LoadedWasmPlugin {
    type = "wasm";
    semantic = false;
    #instance;
    #plugin_index;

    constructor(token, name, stage, instance, index) {
      if (token !== key) throw new TypeError("Use loadWasmPlugins to create a Wasm plugin");
      this.name = name;
      this.stage = stage;
      this.#instance = instance;
      this.#plugin_index = index;
      Object.freeze(this);
    }

    static {
      readWasmPlugin = plugin => {
        if (!(#instance in plugin)) throw new TypeError("Wasm plugin was not loaded by this binding");
        return { instance: plugin.#instance, index: plugin.#plugin_index };
      };
    }
  }

  async function loadWasmPlugins(plugins) {
    if (!Array.isArray(plugins)) throw new TypeError("plugins must be an array");
    if (plugins.length === 0) return [];
    const entries = [];
    let size = 0;
    for (const plugin of plugins) {
      if (!plugin || typeof plugin !== "object" || "visitor" in plugin) {
        throw new TypeError("expected a Wasm plugin descriptor without a visitor");
      }
      if (!Object.hasOwn(plugin, "trusted") || plugin.trusted !== true) {
        throw new TypeError("Wasm plugins require an explicit trusted: true");
      }
      const { name, stage = "afterParse", semantic = false, source, options } = plugin;
      if (typeof name !== "string" || !name.length) throw new TypeError("plugin name must be a non-empty string");
      if (stage !== "afterParse" && stage !== "beforeCodegen") throw new TypeError("invalid Wasm plugin stage");
      if (semantic !== false) throw new TypeError("Wasm plugin semantic must be false or omitted");
      const bytes = sourceBytes(source);
      const json = JSON.stringify(options === undefined ? {} : options);
      if (json === undefined) throw new TypeError("Wasm plugin options must be JSON-serializable");
      entries.push({ name, stage, bytes, json });
      size += 4 + bytes.byteLength;
    }
    const sources = new Uint8Array(size);
    const view = new DataView(sources.buffer);
    let offset = 0;
    for (const { bytes } of entries) {
      view.setUint32(offset, bytes.byteLength, true);
      sources.set(bytes, offset + 4);
      offset += 4 + bytes.byteLength;
    }
    if (!binding.relinkWasmPlugins) throw new Error("Wasm plugins are not supported on this platform");
    const [wasm, exports] = binding.relinkWasmPlugins(sources);
    const guest = await instantiateWasmPlugin(wasm, entries.map(entry => entry.json));
    const instance = binding.bindWasmPlugins(guest, exports);
    return entries.map(({ name, stage }, index) => new LoadedWasmPlugin(key, name, stage, instance, index));
  }

  return { loadWasmPlugins, LoadedWasmPlugin, readWasmPlugin };
}
