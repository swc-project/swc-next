const cache = new Map();
const Registry = class {
    static seen = new Set();
    get(key) {
        return cache.get(key);
    }
};
const entries = new Map();
class Store {
    static seen = new WeakSet();
    get(key) {
        return entries.get(key);
    }
}
