register(function () {
  var first = load(), second = load();
  function helper() { first(); }
  function run() { return second(); }
  listen(function (event) {
    helper();
    run();
    return observe(event);
    run();
  });
});
