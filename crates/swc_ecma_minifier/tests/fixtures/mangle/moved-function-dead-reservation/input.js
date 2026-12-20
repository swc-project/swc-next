register(function () {
  var first = load(), second = load();
  function debug() { first(); }
  function run() { second(); }
  if (false) run();
  listen(function (event) { if (false) debug(); run(); observe(event); });
});
