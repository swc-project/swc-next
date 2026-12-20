function register() {
  var current = load();
  function handler(value) { current(); }
  listen(function (current) {
    const callback = handler;
    current = get();
    callback(current, Math.sqrt(4));
  });
}
