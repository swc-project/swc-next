function coalesce(x) { return x !== null && void 0 !== x ? x : fallback(); }
function access(x) { return x === null || x === undefined ? void 0 : x[key()].method(arg()); }
function call(x) { return x !== void 0 && x !== null ? x(arg()) : undefined; }
function temp() { var t; return (t = get()) === null || t === void 0 ? void 0 : t.value; }
function local() { const x = get(); return x !== null && x !== void 0 ? x : fallback(); }
function assign(x) { return x || (x = init()); }
function tempFallback() { var t; return (t = get()) !== null && t !== void 0 ? t : fallback(); }
function observed() { var t; const value = (t = get()) === null || t === void 0 ? void 0 : t.value; return consume(value, t); }
function detached(obj) { const f = obj.method; return f === null || f === void 0 ? void 0 : f(); }
function callback(obj) { var t; return (t = obj.method) === null || t === void 0 ? void 0 : t(arg()); }
