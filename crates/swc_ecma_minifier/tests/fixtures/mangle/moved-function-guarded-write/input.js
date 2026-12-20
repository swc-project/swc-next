function f(dep) {
  function h(a) { dep(a); }
  listen(function () {
    var value;
    value = get();
    if (ready) {
      const cb = h;
      cb(value);
    }
  });
}
