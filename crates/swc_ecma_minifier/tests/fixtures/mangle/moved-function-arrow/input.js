register(function () {
  var first = load(), second = load();
  const keep = () => first();
  function run() { second(); }
  if (false) run();
  listen(function (event) { run(); keep(); });
});
