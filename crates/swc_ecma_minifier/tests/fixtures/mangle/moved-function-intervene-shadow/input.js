function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function () {
    var dep = get();
    other(); observe(dep);
    const callback = handler;
    callback();
  });
}
