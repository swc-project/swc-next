function f(dep) {
  function h() { dep(); }
  listen(function () {
    var unused = ready && get();
    const cb = h;
    cb();
  });
}
