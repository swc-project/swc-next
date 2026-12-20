function setup(dep) {
  function h(x) { dep(x); }
  listen(function () {
    const opts = get();
    switch (value) {
      case 1: {
        const cb = h;
        cb(opts);
      }
    }
  });
}
