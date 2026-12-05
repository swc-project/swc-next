for (;;) { if (a) break; b(); }
for (; x;) { if (a) break; b(); c(); }
for (i = 0; i < n; i++) { v = f(i); if (v === false) break; }
while (x) { if (a) break; if (!b) break; c(); }
while (x) { if (a) break; else { var y = 1; f(y); } g(); }
while (x) if (a) b(); else break;
while (x) { if (a) { b(); break; } c(); }
l: for (;;) { if (a) break l; b(); }
while (x) { a(); if (b) break; c(); }
for (; x;) { a(); if (b) c(); else break; d(); }
