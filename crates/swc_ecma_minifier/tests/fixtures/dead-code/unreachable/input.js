export function a() { return 1; b(); }
export function c(d) { if (d) throw Error("e"); else return 2; f(); }
export function g() { throw Error("h"); let i = j(); if (!i) throw Error("k"); return i; }
export function l() { return m(); function m() { return 1; } n(); }
export function o() { return p; var p = 1; }
export function q() { return () => r; let r = 1; }
export function s(t) { for (;;) { if (t) continue; break; t(); } }
export function u(v) { switch (v) { case 1: w(); break; x(); case 2: y(); } }
export function z() { const aa = 1; return aa; bb(aa); }
export function cc() { return; { function dd() {} } }
export function ee() { if (true) { throw Error("ff"); } const gg = hh(); return gg; }
export function gg(x) { if (x) { return hh(1); var a = ii(1); } else { return hh(2); var b = ii(2); } var c = hh(3); function hh(y) { return 7 - y; } return b || c; }
export function kk() { return eval("ll"); var ll = 1; }
export function mm() { return nn; var oo = 1; function nn() { return oo; } }
