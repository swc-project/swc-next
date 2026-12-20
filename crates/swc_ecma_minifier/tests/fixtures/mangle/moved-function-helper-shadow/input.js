function register() {
  var dep = load();
  function helper() { dep(); }
  function handler() { helper(); }
  listen(function (dep) {
    const callback = handler;
    callback();
    observe(dep);
  });
}
