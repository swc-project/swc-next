function f(a, b) { return a ? a : b; }
function g(a, b) { return a ? b() : a; }
function h(a) { return a ? b : c ? c : d; }
function i(a) { const b = a(); return b ? b : c; }
x = a ? b || c : c;
