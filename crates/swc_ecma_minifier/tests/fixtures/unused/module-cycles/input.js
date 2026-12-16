const t = { b }; function a() { return t.b() + t.b() } function b() { return a() + a() } class A { a() { return new B() } } class B { b() { return new A() } } export const x = 1
