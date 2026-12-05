if (a) b();
x = !a ? b : c;
function f(a, b) { return a ? b : a; }
function g(a) { if (a) return; else b(); c(); }
