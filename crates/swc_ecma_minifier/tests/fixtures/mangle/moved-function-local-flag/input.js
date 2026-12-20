register(function () {
  var first = load(), second = load();
  if (enabled) var keep = function () { first(); };
  function run() { second(); }
  const debugMode = false;
  if (debugMode) run();
  listen(function (event) { if (enabled) keep(); run(); observe(event); });
});
