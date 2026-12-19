function f() { var a = g(); k(); use(a, () => b); return; var b; }
function h() { var a = g(); if (a) return; var b; use(() => b); }
