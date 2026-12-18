function assignOr(x) { return x || (x = init()); }
function assignAnd(x) { return x && (x = init()); }
function assignNullish(x) { return x !== null && x !== void 0 ? x : (x = init()); }
function guard(x) { if (!x) x = init(); return x; }
