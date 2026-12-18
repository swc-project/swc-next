function loose(x) { return x == null ? void 0 : x.value; }
function falsy(x) { return x && x.value; }
function getter(x) { return x.a === null || x.a === void 0 ? void 0 : x.a.value; }
function mismatch(x, y) { return x !== null && y !== void 0 ? x : fallback(); }
function shadow(x, undefined) { return x === null || x === undefined ? void 0 : x.value; }
function sideEffect(x) { return x === null || x === void 0 ? void effect() : x.value; }
function global() { return external === null || external === void 0 ? void 0 : external.value; }
function different(x, y) { return x || (y = init()); }
function dynamic(x) { with (scope) { return x || (x = init()); } }
function receiver(x) { return (x === null || x === void 0 ? void 0 : x.method)(); }
function remove(x) { return delete (x === null || x === void 0 ? void 0 : x.value); }
function setter(x) { return x.value || (x.value = init()); }
function duplicate(x) { return x === null || x === null ? void 0 : x.value; }
function direct(x) { eval(code); return x === null || x === void 0 ? void 0 : x.value; }
function tag(x) { return (x === null || x === void 0 ? void 0 : x.method)`tag`; }
