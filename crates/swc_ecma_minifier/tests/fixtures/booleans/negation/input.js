x = !(a && b == c);
x = !(a || b);
if (!(a || b)) c();
if (!a || !b) c(); else d();
(!a || !b || c) && d();
x = !a || !b ? c : d;
