export {};
class I { [a.k]() {} }
class J { [Symbol.iterator]() {} }
class K extends Request { [Symbol.for("x")]() {} static [f()]() {} }
const o = { [Symbol.for("y")]: 1 };
const G = Symbol("g");
class E extends Error {}
class L { [Symbol.for("x")]() { throw new E(); } get [G]() {} }
class M { [b()]() {} ["m"]() {} [c()]() {} }
class N { [Symbol.for("x")]() {} static y = g(); }
export function h(d) { class C { [d]() {} [d.k] = 1; } let D = class { static [d.m]() {} }; return 1; }
export function i(d) { class C { [d(() => C)]() {} } return 1; }
export function j(d) { var k = d.k; class C { [k]() {} } return 1; }
export function k(o) { class C { [o.#b]() {} #b; } let D = class { [#c in o]() {} #c; }; return 1; }
export function l(d) { function key(name) { d(name); return name; } class A { m() { return B; } } class B { [key("b")]() {} m() { return A; } } return 1; }
export function m(d) { class A { static k = d(); m() { return B; } } class B { [A.k]() {} } return 1; }
export class n { #k = Symbol(); m(d) { class C { [this.#k]() { d(); } } return 1; } }
export function p(d) { var r = d(); class A { [(() => { function x() { return y() || r; } function y() { return x(); } return d(); })()]() {} m() { return B; } } class B { m() { return A; } } return 1; }
