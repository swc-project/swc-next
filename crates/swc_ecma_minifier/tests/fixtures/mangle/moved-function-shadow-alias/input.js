function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function (dep) {
    const callback = handler;
    callback();
    observe(dep);
  });
}
