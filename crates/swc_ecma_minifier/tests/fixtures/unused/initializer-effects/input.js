function f(g) { var a = g(); return 1; }
function h(g) { let a = g.x, b = g.y(); return b; }
function i(g) { const a = g(), b = g(); return b; }
function j(g) { var b = g(), a = g(); return b; }
function k(g) { var a = g(), b; return b; }
function l(g) { var a = g.a; function m() { return a; } return 1; }
function m(g) { var a = g.a, b = a.b; return 1; }
function n(g) { let a = g(), b = g(); return a; }
function o(g) { let a = g(() => b), b, c = g(); return [b, c]; }
function p(g) { let a = g(() => b), b; return b; }
function q(g) { let a = 1, b = g(() => c), c; return [a, c]; }
function r(g) { function s() {} var a = g(); var b = { s, a, c: g() }; return 1; }
function s(g) { var a = g(); var b = [a, g()]; return a; }
function t(g) { let a = g(); var b = { a, c: g() }; return 1; }
