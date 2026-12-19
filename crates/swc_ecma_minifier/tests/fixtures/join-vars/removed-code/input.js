function f() { var a = g(); if (0) { var b = 1; } k(); use(a, b); }
function h() { if (0) { var b = 1; } use(b); }
function i() { while (0) { var b = 1; } var c = g(); k(); use(b, c); }
function j() { if (1) { { let q = false; a = function () { q; }; var e = c; } var a = 1; } else { var c = function () {}; } }
