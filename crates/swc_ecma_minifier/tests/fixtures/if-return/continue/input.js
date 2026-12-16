for (;;) { if (a) continue; b(); }
for (;;) { a(); if (b) continue; c(); }
for (;;) { if (a) { b(); continue; } c(); d(); }
for (x in y) { a(); continue; }
do { if (a) continue; b(); } while (x);
for (;;) { if (a) continue; let b = c(); k(); d(b); }
for (;;) { switch (a) { case 1: continue; } b(); }
L: for (;;) { for (;;) { if (a) continue L; b(); } }
