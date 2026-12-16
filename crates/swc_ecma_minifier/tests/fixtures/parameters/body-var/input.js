use((function (a, c = 1) { var a = a * 3 + c; return a; })(2, 3));
use((function (c = 1, ...a) { var a = a.length + c; return a; })(1, 2));
function main() { function setup(opts, cb = function () {}) { var opts = opts || {}; cb(); return opts.name; } return setup({ name: "ok" }); }
function m() { function f(c = 1, a) { var a = a * 3 + c; return a; } return f(3, 2) + f(1, 1); }
use((function (a, c = 1) { var a = 5; return a + c; })(2, 3));
use((function (a, c = 1) { g(); var a = 5; return a + c; function g() { use(a); } })(2, 3));
use((function (Tag, c = 1) { use(<Tag />); var Tag = "span"; return Tag; })("div"));
