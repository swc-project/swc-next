register(function () {
  var first = load(), second = load();
  function debug() { return first(); }
  function run() { return second(); }
  function unusedRun() { run(); }
  listen(function (event) {
    run();
    observe(event);
    function unusedDebug() { debug(); }
  });
});
