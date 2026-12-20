function setup(dep) {
  function h(x) { dep(x); }
  listen(function () {
    let opts;
    if (ready) {
      opts = get();
      const cb = h;
      cb(opts);
    }
  });
}
