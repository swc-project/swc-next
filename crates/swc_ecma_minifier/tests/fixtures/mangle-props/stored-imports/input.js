const holder = {};
holder.ns = await import("./dep.js");
export const assigned = holder.ns.exportedName;
const literal = { ns: await import("./dep.js") };
export const initialized = literal.ns.literalName;
export const local = { localOnly: 1 };
console.log(local.localOnly);
let later;
later = { ns: await import("./dep.js") };
export const reassigned = later.ns.laterName;
export class Loader {
  async load() {
    this.ns = await import("./dep.js");
    return this.ns.loadedName;
  }
}
export class Field {
  ns = import.meta.fieldModule;
  read() {
    return this.ns.fieldName;
  }
}
export class PrivateField {
  #ns = import.meta.privateModule;
  read() {
    return this.#ns.privateFieldName;
  }
}
export class PrivateLoader {
  #ns;
  async load() {
    this.#ns = await import("./dep.js");
    return this.#ns.privateLoadedName;
  }
}
