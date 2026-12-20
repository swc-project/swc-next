function f(ctx) {
  {
    let m = ctx.i(1);
    var alias = m;
    use(m);
  }
  return function (p) { return alias.x(p); };
}
