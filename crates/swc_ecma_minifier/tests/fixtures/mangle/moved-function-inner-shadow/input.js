function register() {
  var orig = load();
  function handler() { const dep = orig; dep(); }
  listen(function (orig) {
    const callback = handler;
    callback();
    observe(orig);
  });
}
