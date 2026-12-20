function register() {
  var dep = load();
  function handler(value) { dep(value); }
  listen(function () {
    var dep = get();
    if (ready) {
      const callback = handler;
      callback(dep);
    }
  });
}
