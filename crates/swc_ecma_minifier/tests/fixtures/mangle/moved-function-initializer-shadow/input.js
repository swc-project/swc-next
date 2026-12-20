function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function (dep) {
    var value = get();
    const callback = handler;
    callback(value);
  });
}
