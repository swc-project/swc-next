function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function () {
    var dep = get();
    observe(dep, dep);
    const callback = handler;
    callback();
  });
}
