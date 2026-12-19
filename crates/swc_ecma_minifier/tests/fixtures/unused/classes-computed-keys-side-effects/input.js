export function f(d) { class C extends d.B { [d.k]() {} [Symbol.iterator]() {} [d.m()]() {} } return 1; }
export function g(d) { let D = class { [d.k]() {} static y = d.z; }; return 1; }
export function h(d) { function g() { return d.x; } class C { [() => g]() {} } return 1; }
