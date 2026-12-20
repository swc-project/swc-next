function register(dep) {
  function handler(x) { dep(x); }
  listen(function () {
    var dep = get();
    switch (flag) {
      case "ready":
        var callback = handler;
        callback(dep);
        break;
      case "busy":
        observe();
        break;
    }
  });
}
