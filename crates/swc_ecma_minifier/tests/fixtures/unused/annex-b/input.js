function f() { { let a = 1; { function a() {} } } return typeof a; }
function g() { { const b = 1; if (x) { function b() {} } } return typeof b; }
function h() { "use strict"; { let c = 1; { function c() {} } } return typeof c; }
function i() { { let d = 1; } }
function j() { { let e; e = 1; { function e() {} } } return typeof e; }
