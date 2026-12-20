register(function () {
  var second = load();
  function keep() { other(); }
  function run() { second(); }
  listen(function () {
    const alias = keep;
    alias();
    run();
    observe();
  });
});
