register(function () {
  var first = load(), second = load();
  if (enabled) var debug = function () { first(); };
  function run() { second(); }
  const config = { debug: false };
  if (config.debug) run();
  listen(function (event) { run(); observe(event); if (enabled) debug(); });
});
