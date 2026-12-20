consume(function () {
  var left = get(), right = get();
  function spared() { left(); }
  function helper() { right(); return 1; }
  if (false) helper();
  send(function (x) { helper(); observe(x, spared); });
});
