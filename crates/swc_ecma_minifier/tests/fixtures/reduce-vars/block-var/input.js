function a(x) { if (x) { var b = 1; return b + x; } return 0; }
function c(x) { for (var i = 0; i < x; i++) { var b = 5; use(b, i); } }
function d(x) { if (x) { var b = 2; use(() => b); } }
function e(x) { if (x) { var b = 2; use(b); } return b; }
function f(x) { if (x) { use(b); var b = 2; } }
function g(x) { if (x) { h(); var b = 2; use(b); function h() { use(b); } } }
function h(x) { switch (x) { case 1: var b = 2; case 2: use(b); } }
function i(x) { if (x) { var b = 2; b++; use(b); } }
