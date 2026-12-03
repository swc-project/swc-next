function f(a) { function g() { return 1; } var h = g; a.b = h; }
function i() { var j = (undefined && undefined.k) || function () { return 2; }; return j(); }
function l() { function m() { return 3; } function n() { return m(); } return m(); }
