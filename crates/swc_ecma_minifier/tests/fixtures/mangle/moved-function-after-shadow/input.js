function register() {
  var dep = load();
  function handler(x) { dep(x); }
  listen(function () {
    var dep = get();
    const callback = handler;
    callback(x);
    observe(dep);
  });
}
