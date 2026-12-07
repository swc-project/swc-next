function f(a) { function g(b) { return b + 1; } return g(a); }
function h() { i(); function i() { log(); } }
function j(a) { var k = function (b) { return b * 2; }; return k(a); }
function l(a) { const m = (b) => b + this.c; return m(a); }
function n() { function o() { return o; } return o(); }
function p(a) { function q(b) { log(b); } for (const b of a) q(b); }
