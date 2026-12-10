function coalesce(x) { return x !== null && x !== void 0 ? x : fallback(); }
function access(x) { return x === null || x === void 0 ? void 0 : x.value; }
function assign(x) { return x || (x = init()); }
function caught() { try { run(); } catch (e) { recover(); } }
