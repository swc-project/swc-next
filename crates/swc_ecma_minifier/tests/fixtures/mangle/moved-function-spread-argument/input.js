function register() {
  var current = load();
  function handler(value) { current(value); }
  listen(function (current) {
    const callback = handler;
    current = get();
    callback(...[current, 1]);
  });
}
