function f() { const a = g(); a = 1; }
function h() { const b = g(); b++; }
function i() { const c = g(); [c] = d; }
function j() { const e = g(); eval("use(e)"); }
function k() { const l = g(); with (o) use(l); }
