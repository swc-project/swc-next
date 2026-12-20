register(function () {
  var first = load(), second = load();
  function keep() { if (false) first(); other(); }
  function run() { second(); }
  listen(function (event) { keep(); run(); return observe(event); run(); });
});
