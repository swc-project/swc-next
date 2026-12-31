// A module has one import.meta object, shared across all of its references.
export function _module_meta(load, mod, filename, dirname) {
  if (filename !== void 0) {
    return Object.assign(Object.create(null), {
      url: load("url").pathToFileURL(filename).href,
      filename,
      dirname,
      main: load.main === mod,
      resolve: name => load.resolve(name),
    });
  }
  if (mod) {
    const uri = mod.uri;
    const resolve = name => load.toUrl(name);
    return Object.assign(Object.create(null), {
      url: uri && typeof document !== "undefined" && document.baseURI && typeof URL === "function"
        ? new URL(uri, document.baseURI).href
        : uri,
      filename: uri && uri.split("/").pop(),
      dirname: typeof load.toUrl === "function" ? resolve(".") : void 0,
      main: mod.id === "main",
      resolve,
    });
  }
  const script = typeof document !== "undefined" && document.currentScript;
  return Object.assign(Object.create(null), { url: script ? script.src : void 0 });
}
