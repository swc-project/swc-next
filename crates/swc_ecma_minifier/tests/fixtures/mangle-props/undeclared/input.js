window.appConfig = { debug: true };
export function f(object) {
  return [object.appConfig, object.debug, object.local];
}
