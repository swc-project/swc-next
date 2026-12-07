function named(r) { var d = function f() { r.push(f); }; [0, 1].map(() => d()); }
function callee(r) { var d = function () { r.push(arguments.callee); }; [0, 1].map(() => d()); }
function same(r) { var d = function f() { r.push(f); }; return d(); }
function generator() { function* g() { yield 1; } return () => g(); }
function iterator() { function* g() { yield 1; } return g(); }
