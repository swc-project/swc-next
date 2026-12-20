function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function () {
    var dep = get();
    const callback = handler;
    callback(dep);
    observe(dep);
  });
}
