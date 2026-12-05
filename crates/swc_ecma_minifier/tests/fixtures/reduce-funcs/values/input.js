function f(a) { function g() { return 1; } a.b = g; }
function h(a) { a.b = { c: i }; function i() {} }
function j(a) { function k() {} for (const b of a) b.c = k; }
function l() { function m() {} return delete m; }
function n(a) { var o = () => 1; return { o }; }
