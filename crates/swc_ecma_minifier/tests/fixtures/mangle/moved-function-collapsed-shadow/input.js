register(function () {
  var dep = load();
  function handler() { dep(); }
  listen(function () {
    const dep = get();
    observe(dep);
    const callback = handler;
    callback();
  });
});
