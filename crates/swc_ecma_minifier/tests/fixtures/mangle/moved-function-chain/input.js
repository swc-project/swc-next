register(function () {
  function load() { fetchData(); }
  var fetchData = client;
  function start() { load(); }
  listen(function (event) { start(); });
});
