register(function () {
  var first = load(), second = load();
  function* keep() { yield first(); }
  function run() { second(); }
  if (false) run();
  listen(function (event) { run(); keep().next(); });
});
