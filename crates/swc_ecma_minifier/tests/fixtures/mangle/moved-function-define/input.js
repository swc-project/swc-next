register(function () {
  var first = load(), second = load();
  function debug() { first(); }
  function run() { second(); }
  DEBUG ? run() : 0;
  listen(function (event) { DEBUG ? debug() : 0; run(); observe(event); });
});
