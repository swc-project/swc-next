let a = source(); const b = source(); use(a, b);
export function f() { const c = g(), { d, e: [h] } = c; let i = c; use(c, d, h, i); }
