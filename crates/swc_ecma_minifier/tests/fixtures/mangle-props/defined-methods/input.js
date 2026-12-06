export const adapter = {};
Object.defineProperty(adapter, "hasOwnProperty", { value(key) { return key === "_token"; } });
export const result = [adapter.hasOwnProperty("_token"), { _token: 1 }];
