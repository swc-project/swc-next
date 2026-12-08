function f(a, b) { return a; }
var g = (a, b) => a;
var o = { m(a, b) { return a; }, set x(v) {} };
function h(a, b) { return arguments; }
function i(a, b) { return function () { return a; }; }
use(f, g, o, h, i);
function j(a, b) { if (0) h(b); return a; }
