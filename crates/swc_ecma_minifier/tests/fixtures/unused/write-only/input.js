function f(d) { var a; a = d; return 1; }
function g(d) { let a = 1; a = d(), a = 2; return 1; }
function h(d) { var a, b = d.b; a = b; function k() { a = 1; } return k; }
function i(d) { var a; a = d; return a; }
function j(d) { var a; a += d; return 1; }
function k(d) { var a; return a = d; }
function l(d) { const a = 1; d(() => { a = 2; }); }
function m(d) { var s = d.s, t = s, a; a = t; return 1; }
function n(d) { d(() => { a = 1; }); let a; return 42; }
function o(d) { var v = d(), a; a = class { static x = v; }; return 1; }
function p(d) { var a, b = [d]; a = class extends d.C { m() { return b; } }; return 1; }
function q(d) { var a; return function (x = (a = y, 1), y) { return x; }; }
function r(d) { var b = d.x, c = d.y, a; a = b === c; return 1; }
function s(e) { let l = false; e.on("close", function () { l = false; }); return e; }
function w(b) { let a; return a = b; }
