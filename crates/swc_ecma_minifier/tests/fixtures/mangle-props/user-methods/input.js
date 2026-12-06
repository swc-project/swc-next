export const store = { _cached: 1, hasOwnProperty(key) { return key === "_cached"; } };
export const object = { _owned: 2, _renamed: 3 };
export const own = [store.hasOwnProperty("_cached"), object.hasOwnProperty("_owned"), Object.prototype.hasOwnProperty.call(object, "_renamed")];
