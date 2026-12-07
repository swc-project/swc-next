export function f() { function g(a, b) { return a; } return g(1); }
export function h(x) { var k = function (a, b, c) { use(a, c); }; k(x, 2); }
export function i(x) { var k = function (a, b) { use(a, b); }; k(x); }
export function j() { function k(a) { use(); } k?.(); }
