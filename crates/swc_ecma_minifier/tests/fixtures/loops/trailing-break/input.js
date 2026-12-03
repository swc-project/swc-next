for (;;) { var a = f(); if (a) break; }
for (;;) { var a = f(); if (g()) continue; if (a) break; }
for (;;) { var a = f(); for (;;) if (g()) continue; if (a) break; }
for (; x;) { var a = f(); if (a) break; }
for (;;) { let a = f(); if (a) break; g(() => a); }
for (;;) { let b = f(); g(() => b); if (a) break; }
for (;;) { let a = f(); g(() => a); if (a) break; }
