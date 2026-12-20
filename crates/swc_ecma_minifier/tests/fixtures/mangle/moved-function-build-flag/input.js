register(function () {
  var first = load(), second = load();
  function helper() { first(); }
  function run() { return second(); }
  const exitEarly = true;
  listen(function (event) {
    helper();
    run();
    if (exitEarly) return observe(event);
    run();
  });
});
