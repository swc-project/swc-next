function f(a) { function g() { return a; } return function (a) { return g(); }; }
function h(a) { function i() { return a; } return function () { var a = 2; return i(); }; }
function j(a) { function k() { return a; } return function () { var a = l(); return [a, k()]; }; }
