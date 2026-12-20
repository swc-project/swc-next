function setup(dep) {
  function h(x) { dep(x); }
  listen(function () {
    const enabled = true;
    const cb = enabled ? h : null;
    cb(data);
  });
}
