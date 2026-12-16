function a() { var o = {}; o.x = 1; o["y-z"] = "s"; o[2] = [3]; use(o, o); }
function b() { var o = {}; o.x = 1; o.y = 2; return o; }
function c() { let o = { x: 1 }; o.y = 2, g(); o.z = 3; use(o, o); }
function d() { var o = {}; o.x = o; o.y = g(); use(o, o); }
function e() { var o = {}; o.f = () => o; o.g = function () {}; use(o, o); }
function f() { var o = { x: 1 }; o.x = 2; use(o, o); }
function h() { var o = {}; o.__proto__ = p; o["__proto__"] = p; use(o, o); }
function i() { var o = { set x(v) {} }; o.x = 1; use(o, o); }
function j() { var o = { __proto__: p }; o.x = 1; use(o, o); }
function k() { let o = {}; o.a = 1; o.b = /*#__PURE__*/ g(); use(o, o); }
function l(x) { with (x) { var o = {}; o.a = 1; use(o, o); } }
var t = {}; t.a = 1; use(t, t);
