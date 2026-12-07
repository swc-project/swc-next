function f(d) { class C extends d.B { m() { d(); } } return 1; }
function g(d) { var C = class extends d.B { m() {} }; return 1; }
function h(d) { class C { static x = d(); } return 1; }
function i(d) { class C { [d]() {} } return 1; }
function j(d) { class C { static { d(); } } return 1; }
function k(d) { class C { static m() { return C; } } return 1; }
function l(d) { var n = "N", s = Symbol.for(n), _a; var E = class extends d.B { constructor() { super(); this[_a] = 1; } static is(e) { return d.has(e, n); } }; _a = s; return 1; }
function m(d) { class C extends d(() => C) {} }
function n(d) { "use strict"; var a = class C extends d(() => C) {}; return 1; }
function o(d) { var a = class { static ["prototype"]() {} }; return 1; }
function p(d, code) { "use strict"; (class C extends d(() => eval(code)) {}); return 1; }
