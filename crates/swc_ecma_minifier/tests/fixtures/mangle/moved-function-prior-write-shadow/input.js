function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function (dep) {
    dep = get();
    observe(dep);
    const callback = handler;
    callback(dep);
  });
}
