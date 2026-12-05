function f(o) { for (var k in o) use(k); }
function g(o) { var a = use(); for (var k in o) use(a, k); }
function h(o) { for (var k in o) use(k); if (o) { var x; use(x); } }
