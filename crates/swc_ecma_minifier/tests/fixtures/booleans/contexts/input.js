if (!!a) b();
x = !!(a < b);
x = !!a;
while (!!c) d();
x = !!(a && b < c);
x = !!(a < b && c < d);
x = !!(a || b) ? c : d;
