export const a = { b(c) { return c.d; }, e() { return 1; }, async f(g) { return await g; } };
export const h = { i() { return this.j; }, k() { return arguments[0]; }, l() { return super.m; } };
export const n = { *o() { return 1; }, get p() { return 1; }, __proto__() { return 1; }, ["__proto__"]() { return 1; } };
export const q = { r() { s(); }, t() { return () => this; }, u() { return function () { return this; }; } };
export const x = { y() { return eval("this"); } };
