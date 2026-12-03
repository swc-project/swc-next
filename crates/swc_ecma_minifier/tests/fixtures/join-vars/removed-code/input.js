function f() { var a = g(); if (0) { var b = 1; } use(a, b); }
function h() { if (0) { var b = 1; } use(b); }
function i() { while (0) { var b = 1; } var c = g(); use(b, c); }
