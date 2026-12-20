g(function () {
  var c = o;
  function init() { c(); }
  const unused = init;
  g(function (x) { init(); return x; });
});
