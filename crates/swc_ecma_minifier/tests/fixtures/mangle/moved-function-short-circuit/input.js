register(function () {
  var first = load(), second = load();
  if (enabled) var keep = function () { first(); };
  function run() { second(); }
  false && run();
  listen(function (event) { run(); if (enabled) keep(); observe(event); });
});
