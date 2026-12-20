function build(ctx) {
  var mod = ctx.i(1);
  var alias = mod;
  return [mod, function(p, mod) { return alias.x; }];
}
