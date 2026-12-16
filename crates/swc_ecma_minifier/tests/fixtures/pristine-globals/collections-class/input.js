const cache = new Map();
const Registry = class {
    static seen = new Set();
    get(key) {
        return cache.get(key);
    }
};
