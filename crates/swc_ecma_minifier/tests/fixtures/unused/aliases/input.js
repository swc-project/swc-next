export function a() { var b = function () { return c(); }, d = b, c = function () {}; }
export function e(f) { var g = function () { return h; }, i = g, h = f; return f; }
export function j() { let k = function () {}, l = k; return l; }
export function k() { var l = m(); var n = class { static o = l; }; return 1; }
export function p() { var q = m(); var r = q === null || q === void 0; return 1; }
