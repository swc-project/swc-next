export function a(b) { return (function (c) { return c.d; })(b); }
export function e(b) { return ((c, f) => c + f)(b, 1); }
export function g(b) { return (function (c) { return c === "h" ? 1 : 2; })("h"); }
export function i(b) { return (function (c) { return c; })(); }
export function j(b) { return (function (c) { return c.d; })(b.e); }
export function k(b) { return (function (c) { return this.d + c; })(b); }
export function l(b) { return (function (c) { return [c, c]; })(b); }
export function m(b) { return (function (c) { return () => c; })(b); }
export function n(b) { function o(c) { return c + 1; } return o(b); }
export function p(b) { function q() { return !!(b.c && b.d); } if (q() && b.e) r(); }
export function s() { return (function (t) { return (function () { return t + 1; })(); })(1); }
export function u(v) { return (function (w) { return function () { if (w) v(); }; })(0); }
export const v = (() => eval(""))();
export function w(b) { return (() => b.c)()(); }
export function x(b) { return delete (() => b.c)(); }
export function y(b) { return (function (c) { return (function (d) { return d + c; })(1); })(b); }
export function z() { const b = ((c) => c + 1)(1); return b * b; }
export function a1(b) { return ((c) => c === null || c === void 0)(b); }
export function a2(b) { return (function (c) { return c ? c : {}; })(b); }
export function a3(b) { const c = d(); return c(b); function e(f) { return f.g; } function d() { return b ? e : 0; } }
export function a4(b) { return ((c) => ((d) => b.e)(c)())(1); }
export function a5(b) { var c = d(b); return (function (e) { return e.f(1); })(c); }
export function a6() { var b = (function () { return function (c) { return [c]; }; })(); return function (d) { return b(d); }; }
export function a7() { const b = ((c) => ((d) => d * c)(3))(2); return b + b; }
export function a8() { function b(c) { return c * c; } var d = b(3); return [d, d]; }
export function a9() { return [((b) => [b])(true), ((c) => [c])(-1)]; }
export function b1() { var c = function (d) { return d * d; }; var e = c(3); return [e, e]; }
export function b2() { var c = d(3); var d = function (e) { return e * e; }; return [c, c]; }
