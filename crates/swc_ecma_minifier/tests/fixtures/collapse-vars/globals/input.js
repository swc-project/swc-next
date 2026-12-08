export function a(b) { const c = b.d || "e"; return Object.assign({ f: c }, b); }
export function g(b) { const c = b.d; return Math.max(c, 1); }
export function h(b) { const c = b.d; return foo(c); }
export function i(b) { const c = b.d; return RegExp.$1 + c; }
export function j(b) { const c = b.d; return Object[b.e](c); }
