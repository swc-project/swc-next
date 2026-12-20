g(function () {
  function a() {}
  const b = a;
  var h = o;
  function init() { h(); }
  g(function (x) { init(); b(); });
});
