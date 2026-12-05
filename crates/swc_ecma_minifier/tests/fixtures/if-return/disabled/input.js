function f() { if (a) return b; return c; }
function g() { if (a) return; b(); }
function h(a) { return a ? a.b : void 0; }
