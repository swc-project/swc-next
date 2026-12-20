function register() {
  var dep = load();
  function handler() { dep(); }
  listen(function () {
    var dep = get();
    observe(dep ? dep : 1);
    const callback = handler;
    callback();
  });
}
