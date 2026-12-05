function f(a) { return a == null ? void 0 : a.b; }
function g(a) { b(); return a ? a.c : void 0; }
function h() { for (;;) { if (a) return; return b; } }
function i() { if (a) return undefined; else return b; }
function j() { if (a) return void 0; b(); }
const k = () => void 0;
