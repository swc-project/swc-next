register(function () {
  var dep = load();
  function helper() { dep(); }
  function run() { const alias = helper; return alias; }
  listen(function (event) { observe(event, run()); });
});
