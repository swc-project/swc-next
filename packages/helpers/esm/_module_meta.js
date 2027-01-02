// A module has one import.meta object, shared across all of its references.
export function _module_meta(load, mod, filename, dirname) {
  if (filename !== void 0) {
    const { pathToFileURL } = load("url");
    const url = pathToFileURL(filename).href;
    const resolve = specifier => {
      const name = `${specifier}`;
      // Resolve paths against the caller without probing for files or extensions.
      if (/^(?:\/|\.{1,2}(?:\/|$))/.test(name)) return new URL(name, url).href;
      if (URL.canParse(name)) return new URL(name).href;
      if (load("module").isBuiltin(name)) return "node:" + name;
      return pathToFileURL(load.resolve(name)).href;
    };
    return Object.assign(Object.create(null), {
      url,
      filename,
      dirname,
      main: load.main === mod,
      resolve,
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
