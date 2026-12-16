function f(Error) { return new Error(); }
function g() { eval(s); return new TypeError(); }
with (o) new RangeError();
RegExp = R;
x = [new RegExp("a"), new Array()];
function h() { eval(s); new Map; }
with (o) new Set;
WeakMap = W;
new WeakMap;
