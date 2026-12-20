register(function () {
  var first = load(), second = load();
  function debug() { return first(); }
  function run() { return second(); }
  console.log(run());
  listen(function (event) { console.log(debug()); run(); observe(event); });
});
