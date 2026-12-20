function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function () {
    var dep = get();
    if (ready) {
      const callback = handler;
      callback();
    }
    observe(dep);
  });
}
