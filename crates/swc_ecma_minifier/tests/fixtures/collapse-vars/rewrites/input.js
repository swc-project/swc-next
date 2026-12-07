export function repeated(a, b) { const c = a(); return c ? c : b; }
export function joined(a, b) { const c = a(); if (c) return c; return b(); }
export function hoisted(a) { const b = a(); function c() {} return [b, c]; }
export function context(a, b) { const c = (a == null ? void 0 : a.d) && b(); if (c) b(); }
export function target(a) { var b = a(); if (b) return; var c; use(() => c); }
export function split(a) { let b; if (a.length) { b = a[0]; } else { return; } if (b == "c") use(b); }
export function typed(a) { var b = typeof a; if (b === "string") use(); }
