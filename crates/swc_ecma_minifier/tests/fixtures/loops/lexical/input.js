for (;;) { if (a) break; let b = f(); g(() => b); }
for (;;) { if (b) break; let b = f(); g(() => b); }
for (;;) { if (h()) break; function h() {} }
for (;;) { if (eval("b")) break; const b = f(); g(() => b); }
for (let i = 0; i < n; i++) { if (f(() => i)) break; g(); }
