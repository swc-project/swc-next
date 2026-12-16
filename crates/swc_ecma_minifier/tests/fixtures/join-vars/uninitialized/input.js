function f() { var a = g(); x(); var b; if (c) { var d; use(d); } use(b); }
function h() { var x = g(); let a = g(); var b; let c = g(); use(a, b, c, x); }
function i() { if (c) { var d; use(d); } var e = g(); k(); use(e); }
function j(e) { try { use(); } catch (e) { var e; } return e; }
