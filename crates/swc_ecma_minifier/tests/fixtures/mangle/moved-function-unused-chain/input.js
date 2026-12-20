register(function () {
  var first = load(), second = load();
  function helper() { first(); }
  function run() { return second(); }
  function wrapper() { run(); }
  function unused() { wrapper(); }
  listen(function (event) { helper(); run(); observe(event); });
});
