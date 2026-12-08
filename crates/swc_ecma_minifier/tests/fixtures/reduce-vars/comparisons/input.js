export function a() { let b = "production"; if (b === "development" || b === "test") return c(); return d(); }
export function e(f) { let g = "production"; return [g, g, g === f]; }
export function h() { const i = "a long constant string"; return i !== "a long constant string" ? j() : i; }
export function i(j) { const k = "some long value"; return k == 1n || k == 2n || j(k); }
export function l(m) { let n = "production"; if (n === undefined) m(); return n; }
