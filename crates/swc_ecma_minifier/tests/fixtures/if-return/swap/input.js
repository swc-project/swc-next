function a(x) { if (x === "-") { var r = g(); for (;;) h(r); return r; } return x; }
function b(x) { if (!x.slice) { var t = g(x); for (;;) h(t); return t.buffer; } return x.slice(0); }
function c(x) { if (x !== null) { for (;;) h(); throw x; } return 1; }
function d(x) { if (x) { for (;;) h(); return 1; } return 2; }
function e(x) { if (x === 1) { let y = g(); for (;;) h(y); return y; } return 2; }
function f(x) { if (x === 1) { for (;;) h(); return 1; } if (x === 2) return 2; return 3; }
function m(x) { if (x === 0) return 2; if (x === 1) { for (;;) h(); return 1; } return 2; }
function n(x, y) { if (!x) { if (y) return; throw 1; } return h(); }
function p(list) { for (var i = 0; i < list.length; i++) { var it = list[i]; if (!it.ok) { if (it.skip) continue; h(it); return it; } return null; } }
function q(a, b) { if (a() || !b) { var self = this; self.x(); self.y(); return 1; } return 2; }
