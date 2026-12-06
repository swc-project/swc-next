export const store = { _cached: 1, hasOwnProperty(key) { return key === "_cached"; } };
export const object = { _owned: 2, _renamed: 3 };
export const own = [store.hasOwnProperty("_cached"), object.hasOwnProperty("_owned"), Object.prototype.hasOwnProperty.call(object, "_renamed")];
export const adapter = { hasOwnProperty(key) { return key === "_token"; } };
export const called = [adapter.hasOwnProperty.call({ _token: 1 }, "_token"), ({}).hasOwnProperty.call(object, "_empty")];
export const emptyObject = { _empty: 4 };
