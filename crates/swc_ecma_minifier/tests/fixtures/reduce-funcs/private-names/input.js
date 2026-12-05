class A { #c = 1; f(a) { function g(b) { return b.#c; } return class { #c = 2; d() { return g(a); } }; } }
class B { f(a) { function g(b) { return b.c; } return class { #c = 2; d() { return g(a); } }; } }
class C { #c = 1; f(a) { function g(b) { return b.#c; } function h(b) { return g(b); } return class { #c = 2; d() { return h(a); } }; } }
