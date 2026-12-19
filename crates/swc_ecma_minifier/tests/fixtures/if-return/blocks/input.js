function f() { if (a) { b(); return; } c(); d(); }
function g() { if (a) { b(); if (c) return; d(); return; } e(); }
function h() { if (a) { let b = c(); k(); d(b); return; } e(); }
function i() { if (a) { b(); return; } let c = d(); k(); e(c); }
