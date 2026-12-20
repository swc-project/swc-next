register(function () {
  var first = load(), second = load();
  function helper() { first(); }
  function run() { return second(); }
  function unused() { wrapper(); }
  function wrapper() { run(); }
  listen(function (event) { helper(); run(); observe(event); });
});
