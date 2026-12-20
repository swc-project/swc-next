function register() {
  var current = load();
  function handler(value) { current(value); }
  listen(function () {
    const current = get();
    const callback = handler;
    callback(ready && current);
  });
}
