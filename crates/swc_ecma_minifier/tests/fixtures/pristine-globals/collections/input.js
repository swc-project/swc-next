export function setup(e) {
    const cache = new Map();
    const seen = new Set();
    return e.v(1);
}
export function used(e) {
    const cache = new Map(), seen = new Set();
    return cache;
}
export function usedNested(e) {
    const cache = new Map(), state = { seen: new Set() };
    return cache;
}
export function weak(e) {
    new WeakMap;
    new WeakSet;
    return e;
}
export function nested(a, b) {
    x = (new Map, b);
    a ? new Set : new WeakSet;
    return a;
}
export function entries(a, b) {
    new Map([[a, b]]);
    return a;
}
export function local(Map) {
    new Map;
    return 1;
}
