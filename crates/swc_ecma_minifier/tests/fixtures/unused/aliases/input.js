export function a() { var b = function () { return c(); }, d = b, c = function () {}; }
export function e(f) { var g = function () { return h; }, i = g, h = f; return f; }
export function j() { let k = function () {}, l = k; return l; }
