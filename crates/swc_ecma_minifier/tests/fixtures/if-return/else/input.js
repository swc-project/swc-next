function f() { if (a) b(); else return c; d(); }
function g() { if (a) return b; else c(); d(); }
function h() { for (;;) { if (a) break; else b(); c(); } }
function i() { if (a) throw b; else c(); }
