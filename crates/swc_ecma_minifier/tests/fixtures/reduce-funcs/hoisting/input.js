function f() { g(); var g = function () { log(); }; }
function h() { var i = function () { return 1; }; function j() { return i(); } return j; }
function k() { l(); var m = function () {}; function l() { m(); } }
function n() { var a = 1; function o() { return a; } return o; }
