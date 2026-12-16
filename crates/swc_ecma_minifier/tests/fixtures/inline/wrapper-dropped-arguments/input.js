function a() { function noop() {} function setup(b, unused) { return b; } var flag; setup(1, noop); noop(!flag); noop(); return 1; }
function c() { var re = null; return [f(!re), f(), re]; function f(s) { return re; } }
