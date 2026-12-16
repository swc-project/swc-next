export function resolveTransformOptions(context) {
  const rawOptions =
    typeof context.getOptions === "function" ? context.getOptions() : undefined;
  const options =
    rawOptions && typeof rawOptions === "object" ? { ...rawOptions } : {};

  if (options.filename === undefined && context.resourcePath) {
    options.filename = context.resourcePath;
  }
  if (options.sourceMap === undefined) {
    options.sourceMap = Boolean(context.sourceMap);
  }

  return options;
}

/** Use the previous loader's source map as `inputSourceMap` when the final options enable source maps. */
export function withInputSourceMap(options, inputSourceMap) {
  if (options.inputSourceMap !== undefined || !options.sourceMap || !inputSourceMap) {
    return options;
  }
  // Keep the prototype, so that options inherited from it still apply.
  return {
    __proto__: Object.getPrototypeOf(options),
    ...options,
    inputSourceMap:
      typeof inputSourceMap === "string" ? inputSourceMap : JSON.stringify(inputSourceMap),
  };
}

export function normalizeSource(source) {
  if (typeof source === "string") return source;
  if (Buffer.isBuffer(source)) return source.toString("utf8");
  if (source instanceof Uint8Array) {
    return Buffer.from(source.buffer, source.byteOffset, source.byteLength).toString("utf8");
  }
  throw new TypeError("Expected source to be a string or Buffer");
}
