register(function () {
  var first = load(), second = load();
  if (enabled) var debug = function () { first(); };
  function run() { second(); }
  if (false) run();
  listen(function (event) { debug(); run(); observe(event); });
});
