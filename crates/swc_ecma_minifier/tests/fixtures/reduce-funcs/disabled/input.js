function f(a) { function g(b) { return b + 1; } return g(a); }
function h(a) { var i = () => 1; a.b = i; }
