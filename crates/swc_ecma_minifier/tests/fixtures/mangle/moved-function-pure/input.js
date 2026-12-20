register(function () {
  var first = load(), second = load();
  function debug() { return first(); }
  function run() { return second(); }
  /*#__PURE__*/ run();
  listen(function (event) {
    run();
    observe(event);
    /*#__PURE__*/ debug();
  });
});
