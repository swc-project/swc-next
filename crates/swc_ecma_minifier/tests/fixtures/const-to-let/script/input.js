const a = source();
{ const b = source(); use(a, b); }
function f() { const c = source(); use(c); }
