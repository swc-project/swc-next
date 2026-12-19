function f(d) { class C extends d(function () { return this; }) {} return 1; }
function g(d) { var C = class extends d(() => 1) {}; return 1; }
function h(d) { class C extends d.B {} return 1; }
function i(d) { "use strict"; class C extends d(function () { return this; }) {} return 1; }
function j(d) { class C extends d[{ toString() { return "B"; } }] {} return 1; }
function k(d) { class C extends ({ get B() { return d(this); } }).B {} return 1; }
function l(d) { class C { [d(function () { return this; })]() {} } return 1; }
function m(d) { class C { [d.k]() {} } return 1; }
