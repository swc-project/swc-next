g(function () {
  var h = o;
  function walk(n) {
    if (n) {
      h(n);
      walk(n.next);
    }
  }
  if (c) {
    let x = q(), y = q();
    walk(x);
    u(y, y, x);
  }
});
