register(function () {
  var first = load(), second = load();
  function keep() { first(); }
  function run() { second(); }
  if (false) run();
  listen(function (event) { run(); /*#__NOINLINE__*/ keep(); });
});
