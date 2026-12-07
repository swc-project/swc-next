window.appConfig = { debug: true };
export function f(object) {
  return [object.appConfig, object.debug, object.local];
}
export const version = (globalThis.hostAPI ?? {})._version;
export const host = (globalThis.process ? globalThis.process : {})._host;
const api = globalThis.process || {};
export const versions = (0, api)._versions;
export const versioned = { _version: 1, _host: 2, _versions: 3 };
export function define() {
  const KEY = "myFeature";
  Object.defineProperty(globalThis, KEY, { value: 1, configurable: true });
}
export function read() { const KEY = "myFeature"; return globalThis[KEY]; }
export function has() { const KEY = "myFeature"; return KEY in globalThis; }
export function pick() { const KEY = "myFeature"; const { [KEY]: value } = globalThis; return value; }
export const features = { myFeature: 1 };
