do { a(); b(); } while (false);
do { a(); if (b) break; c(); } while (0);
do { a(); if (b) continue; c(); } while (0);
do { for (;;) if (a) break; switch (b) { case 1: break; } } while (0);
l: do { a(); if (b) break l; c(); } while (0);
l: do { for (;;) continue l; } while (0);
do { let a = f(); g(() => a); } while (0);
