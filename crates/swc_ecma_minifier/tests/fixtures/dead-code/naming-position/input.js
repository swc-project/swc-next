var a = 1 ? function () {} : 0;
b = 0 || (() => 1);
var c = { k: null ?? class {} };
var [d = 1 && function () {}] = [];
x = { e(p = 0 ? 1 : () => 1) { return p; } };
f(1 ? function () {} : 0);
