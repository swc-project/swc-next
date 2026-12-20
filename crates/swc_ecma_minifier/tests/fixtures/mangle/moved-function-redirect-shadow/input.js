function register() {
  var orig = load();
  const dep = orig;
  function handler() { dep(); }
  listen(function (orig) {
    const callback = handler;
    callback();
    observe(orig);
  });
}
