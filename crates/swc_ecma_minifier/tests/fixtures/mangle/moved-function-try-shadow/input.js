function f(dep) {
  function h(a) { dep(a); }
  listen(function () {
    var value = get();
    try {
      const cb = h;
      cb(value);
    } catch (e) {
      log(e);
    }
  });
}
