function setup(dep) {
  function h(x) { dep(x); }
  listen(function () {
    const opts = {};
    const cb = h;
    cb(ready && opts);
  });
}
